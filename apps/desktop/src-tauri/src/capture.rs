use base64::{engine::general_purpose::STANDARD, Engine};
use netstudio_core::{
    capture::{parse, Capture, MAX_CAPTURE_BYTES},
    ErrorDto,
};
use std::{
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};
use tauri::State;

#[path = "capture_cache.rs"]
mod cache;
use cache::{CaptureCache, Summary};

use netstudio_core::capture::streaming::{Reader, MAX_CHUNK};

const IMPORT_IDLE_LIMIT: Duration = Duration::from_secs(120);
type ImportSlot = Mutex<Option<Import>>;

struct Import {
    id: String,
    last_activity: Instant,
    reader: Reader,
    permit: tokio::sync::OwnedSemaphorePermit,
}

pub struct CaptureState(Arc<tokio::sync::Semaphore>, CaptureCache, Arc<ImportSlot>);

impl Default for CaptureState {
    fn default() -> Self {
        Self(
            Arc::new(tokio::sync::Semaphore::new(1)),
            Mutex::new(None),
            Arc::new(Mutex::new(None)),
        )
    }
}

impl CaptureState {
    pub fn stop_on_exit(&self) {
        if let Ok(mut slot) = self.2.try_lock() {
            drop(slot.take());
        }
        if let Ok(mut cache) = self.1.try_lock() {
            drop(cache.take());
        }
    }
}

// The timer owns only a weak reference; an abandoned import cannot keep the
// application state alive. Never expire a replacement import with another ID.
async fn expire_import(slot: Weak<ImportSlot>, id: String) {
    let mut delay = IMPORT_IDLE_LIMIT;
    loop {
        tokio::time::sleep(delay).await;
        let Some(slot) = slot.upgrade() else {
            return;
        };
        let Ok(mut guard) = slot.lock() else {
            return;
        };
        let Some(import) = guard.as_ref().filter(|i| i.id == id) else {
            return;
        };
        delay = IMPORT_IDLE_LIMIT.saturating_sub(import.last_activity.elapsed());
        if delay.is_zero() {
            drop(guard.take());
            return;
        }
        // Both the lock and strong Arc are dropped before the next await.
    }
}

fn import_conflict() -> ErrorDto {
    ErrorDto {
        code: "conflict",
        message: "Capture import busy, closed or replaced",
        retryable: true,
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    id: String,
    received: usize,
    parsed: usize,
    packets: usize,
    limited: bool,
}

#[tauri::command]
pub fn capture_import_begin(
    size: usize,
    state: State<'_, CaptureState>,
) -> Result<String, ErrorDto> {
    let reader = Reader::new(size).map_err(ErrorDto::validation)?;
    let mut slot = state.2.lock().map_err(|_| import_conflict())?;
    let permit = state
        .0
        .clone()
        .try_acquire_owned()
        .map_err(|_| import_conflict())?;
    cache::clear(&state.1)?;
    let id = uuid::Uuid::new_v4().to_string();
    *slot = Some(Import {
        id: id.clone(),
        last_activity: Instant::now(),
        reader,
        permit,
    });
    drop(slot);
    drop(tauri::async_runtime::spawn(expire_import(
        Arc::downgrade(&state.2),
        id.clone(),
    )));
    Ok(id)
}

#[tauri::command]
pub fn capture_import_append(
    id: String,
    offset: usize,
    data: String,
    state: State<'_, CaptureState>,
) -> Result<ImportProgress, ErrorDto> {
    let mut slot = state.2.lock().map_err(|_| import_conflict())?;
    if slot.as_ref().is_none_or(|import| import.id != id) {
        return Err(import_conflict());
    }
    // Invalid chunks terminate this import; never continue a partially mutated parser.
    let result = (|| {
        if data.len() > MAX_CHUNK.div_ceil(3) * 4 {
            return Err(ErrorDto::validation("Capture chunk exceeds 256 KiB"));
        }
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| ErrorDto::validation("Invalid capture encoding"))?;
        let import = slot.as_mut().ok_or_else(import_conflict)?;
        import
            .reader
            .feed(offset, &bytes)
            .map_err(ErrorDto::validation)?;
        import.last_activity = Instant::now();
        Ok(ImportProgress {
            id: import.id.clone(),
            received: import.reader.received(),
            parsed: import.reader.parsed(),
            packets: import.reader.packets(),
            limited: import.reader.limited(),
        })
    })();
    if result.is_err() {
        drop(slot.take());
    }
    result
}

#[tauri::command]
pub async fn capture_import_finish(
    id: String,
    state: State<'_, CaptureState>,
) -> Result<Summary, ErrorDto> {
    let import = {
        let mut slot = state.2.lock().map_err(|_| import_conflict())?;
        if slot.as_ref().is_none_or(|import| import.id != id) {
            return Err(import_conflict());
        }
        slot.take().ok_or_else(import_conflict)?
    };
    let (capture, _permit) = tokio::task::spawn_blocking(move || {
        let capture = import.reader.finish().map_err(ErrorDto::validation)?;
        Ok::<_, ErrorDto>((capture, import.permit))
    })
    .await
    .map_err(|_| ErrorDto {
        code: "internal",
        message: "Capture finalization worker failed",
        retryable: false,
    })??;
    cache::replace(&state.1, capture)
}

#[tauri::command]
pub fn capture_import_abort(id: String, state: State<'_, CaptureState>) -> Result<(), ErrorDto> {
    let mut slot = state.2.lock().map_err(|_| import_conflict())?;
    if slot.as_ref().is_some_and(|import| import.id == id) {
        drop(slot.take());
    }
    Ok(())
}

#[tauri::command]
pub async fn capture_parse(
    data: String,
    state: State<'_, CaptureState>,
) -> Result<Summary, ErrorDto> {
    // Only explicitly selected bytes, never an arbitrary path or shell command.
    if data.len() > MAX_CAPTURE_BYTES.div_ceil(3) * 4 {
        return Err(ErrorDto::validation("Capture exceeds 8 MiB limit"));
    }
    let permit = state.0.clone().try_acquire_owned().map_err(|_| ErrorDto {
        code: "conflict",
        message: "Capture import already running",
        retryable: true,
    })?;
    cache::clear(&state.1)?;
    let (capture, _permit) = tokio::task::spawn_blocking(move || {
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| ErrorDto::validation("Invalid capture encoding"))?;
        let capture = parse(&bytes).map_err(ErrorDto::validation)?;
        Ok::<_, ErrorDto>((capture, permit))
    })
    .await
    .map_err(|_| ErrorDto {
        code: "internal",
        message: "Capture import worker failed",
        retryable: false,
    })??;
    cache::replace(&state.1, capture)
}

#[tauri::command]
pub async fn capture_lab_analyze(
    request: netstudio_core::lab_protocol::Request,
    state: State<'_, CaptureState>,
) -> Result<netstudio_core::lab_protocol::PairAnalysis, ErrorDto> {
    let permit = state.0.clone().try_acquire_owned().map_err(|_| ErrorDto {
        code: "conflict",
        message: "Capture analysis already running",
        retryable: true,
    })?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        netstudio_core::lab_protocol::analyze_request(request)
    })
    .await
    .map_err(|_| ErrorDto {
        code: "internal",
        message: "Protocol analysis worker failed",
        retryable: false,
    })?
}

// Conversion uses only app-generated paths and fixed native argv, never a
// user-supplied path. A dropped/crashed process may leave staging for inspection.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EtlMode {
    Packets,
    Drops,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Converted {
    capture: Capture,
    cleanup_warning: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertedSummary {
    capture: Summary,
    cleanup_warning: bool,
}

#[tauri::command]
pub fn capture_page(
    id: String,
    page: usize,
    protocol: String,
    query: String,
    state: State<'_, CaptureState>,
) -> Result<cache::Page, ErrorDto> {
    cache::page(&state.1, &id, page, &protocol, &query)
}

#[tauri::command]
pub fn capture_packet(
    id: String,
    number: usize,
    state: State<'_, CaptureState>,
) -> Result<serde_json::Value, ErrorDto> {
    cache::packet(&state.1, &id, number)
}

#[tauri::command]
pub fn capture_stream(
    id: String,
    number: usize,
    state: State<'_, CaptureState>,
) -> Result<serde_json::Value, ErrorDto> {
    cache::stream(&state.1, &id, number)
}

#[tauri::command]
pub fn capture_clear(state: State<'_, CaptureState>) -> Result<(), ErrorDto> {
    let mut slot = state.2.lock().map_err(|_| import_conflict())?;
    // Explicit close also releases an interrupted chunk import.
    drop(slot.take());
    let _permit = state.0.try_acquire().map_err(|_| import_conflict())?;
    cache::clear(&state.1)
}

#[cfg(any(windows, test))]
fn converter_args(mode: EtlMode, component_id: Option<u32>) -> Result<Vec<String>, ErrorDto> {
    if component_id == Some(0) {
        return Err(ErrorDto::validation("Component ID must be positive"));
    }
    let mut args = vec![
        "etl2pcap".into(),
        "input.etl".into(),
        "--out".into(),
        "output.pcapng".into(),
    ];
    if matches!(mode, EtlMode::Drops) {
        args.push("--drop-only".into());
    }
    if let Some(id) = component_id {
        args.extend(["--component-id".into(), id.to_string()]);
    }
    Ok(args)
}

#[cfg(windows)]
mod etl {
    use super::*;
    use crate::local_files;
    use std::{
        fs,
        io::{Read, Write},
        path::{Path, PathBuf},
        process::Stdio,
        time::{Duration, Instant},
    };
    use tauri::Manager;

    fn fail(message: &'static str) -> ErrorDto {
        ErrorDto {
            code: "conversion_failed",
            message,
            retryable: true,
        }
    }

    fn check_output(path: &Path) -> Result<bool, ErrorDto> {
        match fs::symlink_metadata(path) {
            Ok(meta) if local_files::is_link(&meta) || !meta.is_file() => {
                Err(fail("Unexpected conversion output type"))
            }
            Ok(meta) if meta.len() > MAX_CAPTURE_BYTES as u64 => Err(ErrorDto {
                code: "output_limit",
                message: "Converted PCAPNG exceeds 8 MiB analyzer limit",
                retryable: false,
            }),
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(fail("Cannot inspect conversion output")),
        }
    }

    const TERMINATION_UNKNOWN: &str = "conversion_termination_unknown";

    async fn run(dir: &Path, args: &[String]) -> Result<Capture, ErrorDto> {
        if !local_files::existing(dir)?.is_dir() {
            return Err(fail("Invalid conversion directory"));
        }
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| fail("Windows system directory unavailable"))?;
        let exe = root.join("System32").join("pktmon.exe");
        if !exe.is_file() {
            return Err(ErrorDto {
                code: "unsupported",
                message: "Pktmon executable not found",
                retryable: false,
            });
        }
        let output = dir.join("output.pcapng");
        if check_output(&output)? {
            return Err(fail("Conversion output already exists"));
        }
        let mut child = tokio::process::Command::new(exe)
            .args(args)
            .current_dir(dir)
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| fail("Cannot start Pktmon converter"))?;
        let start = Instant::now();
        let result = loop {
            if let Err(e) = check_output(&output) {
                break Err(e);
            }
            if start.elapsed() >= Duration::from_secs(30) {
                break Err(ErrorDto {
                    code: "timeout",
                    message: "ETL conversion timed out",
                    retryable: true,
                });
            }
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break Ok(()),
                Ok(Some(_)) => {
                    break Err(fail(
                        "Pktmon conversion failed; check ETL format and Windows support",
                    ))
                }
                Ok(None) => tokio::time::sleep(Duration::from_millis(100)).await,
                Err(_) => break Err(fail("Cannot determine converter status")),
            }
        };
        if let Err(e) = result {
            // Stop only the child process we spawned, never the global capture.
            let _ = child.start_kill();
            if !matches!(
                tokio::time::timeout(Duration::from_secs(5), child.wait()).await,
                Ok(Ok(_))
            ) {
                return Err(ErrorDto {
                    code: TERMINATION_UNKNOWN,
                    message: "Converter termination not confirmed; temporary files may remain",
                    retryable: false,
                });
            }
            return Err(e);
        }
        if !check_output(&output)? {
            return Err(fail("Converter did not create PCAPNG"));
        }
        local_files::existing(&output)?;
        let file = fs::File::open(&output).map_err(|_| fail("Cannot read converted PCAPNG"))?;
        let mut bytes = Vec::new();
        file.take(MAX_CAPTURE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| fail("Cannot read converted PCAPNG"))?;
        if bytes.len() > MAX_CAPTURE_BYTES {
            return Err(ErrorDto::validation("Converted PCAPNG exceeds 8 MiB"));
        }
        if !bytes.starts_with(&[0x0a, 0x0d, 0x0d, 0x0a]) {
            return Err(fail("Converter output is not PCAPNG"));
        }
        parse(&bytes).map_err(ErrorDto::validation)
    }

    pub async fn convert(
        app: tauri::AppHandle,
        data: String,
        mode: EtlMode,
        component_id: Option<u32>,
    ) -> Result<Converted, ErrorDto> {
        let args = converter_args(mode, component_id)?;
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| ErrorDto::validation("Invalid ETL encoding"))?;
        if bytes.is_empty() || bytes.len() > MAX_CAPTURE_BYTES {
            return Err(ErrorDto::validation("ETL must contain 1 byte to 8 MiB"));
        }
        let root = app
            .path()
            .app_data_dir()
            .map_err(|_| fail("Application directory unavailable"))?;
        let root = local_files::checked_path(
            root.to_str()
                .ok_or_else(|| fail("Invalid application directory"))?,
        )?;
        if !local_files::existing(&root)?.is_dir() {
            return Err(fail("Invalid application directory"));
        }
        let dir = root.join(format!("capture-convert-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).map_err(|_| fail("Cannot create exclusive conversion directory"))?;
        let input = dir.join("input.etl");
        let output = dir.join("output.pcapng");
        let result = async {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&input)
                .map_err(|_| fail("Cannot create ETL staging file"))?;
            file.write_all(&bytes)
                .map_err(|_| fail("Cannot write ETL staging file"))?;
            file.sync_all()
                .map_err(|_| fail("Cannot sync ETL staging file"))?;
            drop(file);
            drop(bytes);
            local_files::existing(&input)?;
            run(&dir, &args).await
        }
        .await;
        // Do not attempt cleanup when process termination is uncertain.
        if result
            .as_ref()
            .err()
            .is_some_and(|e| e.code == TERMINATION_UNKNOWN)
        {
            return result.map(|capture| Converted {
                capture,
                cleanup_warning: true,
            });
        }
        let mut cleanup_warning = false;
        if local_files::existing(&dir).is_ok_and(|meta| meta.is_dir()) {
            for path in [&input, &output] {
                match fs::symlink_metadata(path) {
                    Ok(meta) if meta.is_file() && !local_files::is_link(&meta) => {
                        if fs::remove_file(path).is_err() {
                            cleanup_warning = true;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    _ => cleanup_warning = true,
                }
            }
            if fs::remove_dir(&dir).is_err() {
                cleanup_warning = true;
            }
        } else {
            cleanup_warning = true;
        }
        match result {
            Ok(capture) => Ok(Converted {
                capture,
                cleanup_warning,
            }),
            Err(_) if cleanup_warning => Err(fail(
                "Conversion failed and temporary cleanup was not confirmed",
            )),
            Err(e) => Err(e),
        }
    }
}

#[tauri::command]
pub async fn capture_convert_etl(
    app: tauri::AppHandle,
    data: String,
    mode: EtlMode,
    component_id: Option<u32>,
    state: State<'_, CaptureState>,
) -> Result<ConvertedSummary, ErrorDto> {
    if data.len() > MAX_CAPTURE_BYTES.div_ceil(3) * 4 {
        return Err(ErrorDto::validation("ETL exceeds 8 MiB limit"));
    }
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict",
        message: "Capture import already running",
        retryable: true,
    })?;
    cache::clear(&state.1)?;
    #[cfg(windows)]
    {
        let converted = etl::convert(app, data, mode, component_id).await?;
        Ok(ConvertedSummary {
            capture: cache::replace(&state.1, converted.capture)?,
            cleanup_warning: converted.cleanup_warning,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (app, data, mode, component_id);
        Err(ErrorDto {
            code: "unsupported",
            message: "ETL conversion requires Windows Pktmon",
            retryable: false,
        })
    }
}

#[cfg(test)]
mod conversion_tests {
    use super::*;
    #[test]
    fn only_fixed_paths_and_typed_options() {
        assert_eq!(
            converter_args(EtlMode::Packets, None).unwrap().join(" "),
            "etl2pcap input.etl --out output.pcapng"
        );
        assert_eq!(
            converter_args(EtlMode::Drops, Some(42)).unwrap().join(" "),
            "etl2pcap input.etl --out output.pcapng --drop-only --component-id 42"
        );
        assert!(converter_args(EtlMode::Packets, Some(0)).is_err());
    }
}
