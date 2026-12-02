use base64::{engine::general_purpose::STANDARD, Engine};
use netstudio_core::{capture::{parse, Capture, MAX_CAPTURE_BYTES}, ErrorDto};
use tauri::State;

pub struct CaptureState(tokio::sync::Semaphore);

impl Default for CaptureState {
    fn default() -> Self {
        Self(tokio::sync::Semaphore::new(1))
    }
}

#[tauri::command]
pub async fn capture_parse(data: String, state: State<'_, CaptureState>) -> Result<Capture, ErrorDto> {
    // Only explicitly selected bytes, never an arbitrary path or shell command.
    if data.len() > MAX_CAPTURE_BYTES.div_ceil(3) * 4 {
        return Err(ErrorDto::validation("Capture exceeds 8 MiB limit"));
    }
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict",
        message: "Capture import already running",
        retryable: true,
    })?;
    tokio::task::spawn_blocking(move || {
        let bytes = STANDARD.decode(data)
            .map_err(|_| ErrorDto::validation("Invalid capture encoding"))?;
        parse(&bytes).map_err(ErrorDto::validation)
    }).await.map_err(|_| ErrorDto {
        code: "internal",
        message: "Capture import worker failed",
        retryable: false,
    })?
}

#[tauri::command]
pub async fn capture_lab_analyze(
    request: netstudio_core::lab_protocol::Request,
    state: State<'_, CaptureState>,
) -> Result<netstudio_core::lab_protocol::PairAnalysis, ErrorDto> {
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict", message: "Capture analysis already running", retryable: true,
    })?;
    tokio::task::spawn_blocking(move || netstudio_core::lab_protocol::analyze_request(request))
        .await.map_err(|_| ErrorDto {
            code: "internal", message: "Protocol analysis worker failed", retryable: false,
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

#[cfg(any(windows, test))]
fn converter_args(mode: EtlMode, component_id: Option<u32>) -> Result<Vec<String>, ErrorDto> {
    if component_id == Some(0) {
        return Err(ErrorDto::validation("Component ID must be positive"));
    }
    let mut args = vec!["etl2pcap".into(), "input.etl".into(), "--out".into(), "output.pcapng".into()];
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
    use std::{fs, io::{Read, Write}, path::{Path, PathBuf}, process::Stdio, time::{Duration, Instant}};
    use tauri::Manager;

    fn fail(message: &'static str) -> ErrorDto {
        ErrorDto { code: "conversion_failed", message, retryable: true }
    }

    fn check_output(path: &Path) -> Result<bool, ErrorDto> {
        match fs::symlink_metadata(path) {
            Ok(meta) if local_files::is_link(&meta) || !meta.is_file() => Err(fail("Unexpected conversion output type")),
            Ok(meta) if meta.len() > MAX_CAPTURE_BYTES as u64 => Err(ErrorDto {
                code: "output_limit", message: "Converted PCAPNG exceeds 8 MiB analyzer limit", retryable: false,
            }),
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(fail("Cannot inspect conversion output")),
        }
    }

    const TERMINATION_UNKNOWN: &str = "conversion_termination_unknown";

    async fn run(dir: &Path, args: &[String]) -> Result<Capture, ErrorDto> {
        if !local_files::existing(dir)?.is_dir() { return Err(fail("Invalid conversion directory")); }
        let root = std::env::var_os("SystemRoot").map(PathBuf::from)
            .filter(|p| p.is_absolute()).ok_or_else(|| fail("Windows system directory unavailable"))?;
        let exe = root.join("System32").join("pktmon.exe");
        if !exe.is_file() {
            return Err(ErrorDto { code: "unsupported", message: "Pktmon executable not found", retryable: false });
        }
        let output = dir.join("output.pcapng");
        if check_output(&output)? { return Err(fail("Conversion output already exists")); }
        let mut child = tokio::process::Command::new(exe)
            .args(args).current_dir(dir)
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .kill_on_drop(true).spawn().map_err(|_| fail("Cannot start Pktmon converter"))?;
        let start = Instant::now();
        let result = loop {
            if let Err(e) = check_output(&output) { break Err(e); }
            if start.elapsed() >= Duration::from_secs(30) {
                break Err(ErrorDto { code: "timeout", message: "ETL conversion timed out", retryable: true });
            }
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break Ok(()),
                Ok(Some(_)) => break Err(fail("Pktmon conversion failed; check ETL format and Windows support")),
                Ok(None) => tokio::time::sleep(Duration::from_millis(100)).await,
                Err(_) => break Err(fail("Cannot determine converter status")),
            }
        };
        if let Err(e) = result {
            // Stop only the child process we spawned, never the global capture.
            let _ = child.start_kill();
            if !matches!(tokio::time::timeout(Duration::from_secs(5), child.wait()).await, Ok(Ok(_))) {
                return Err(ErrorDto { code: TERMINATION_UNKNOWN, message: "Converter termination not confirmed; temporary files may remain", retryable: false });
            }
            return Err(e);
        }
        if !check_output(&output)? { return Err(fail("Converter did not create PCAPNG")); }
        local_files::existing(&output)?;
        let file = fs::File::open(&output).map_err(|_| fail("Cannot read converted PCAPNG"))?;
        let mut bytes = Vec::new();
        file.take(MAX_CAPTURE_BYTES as u64 + 1).read_to_end(&mut bytes)
            .map_err(|_| fail("Cannot read converted PCAPNG"))?;
        if bytes.len() > MAX_CAPTURE_BYTES { return Err(ErrorDto::validation("Converted PCAPNG exceeds 8 MiB")); }
        if !bytes.starts_with(&[0x0a, 0x0d, 0x0d, 0x0a]) { return Err(fail("Converter output is not PCAPNG")); }
        parse(&bytes).map_err(ErrorDto::validation)
    }

    pub async fn convert(app: tauri::AppHandle, data: String, mode: EtlMode, component_id: Option<u32>) -> Result<Converted, ErrorDto> {
        let args = converter_args(mode, component_id)?;
        let bytes = STANDARD.decode(data).map_err(|_| ErrorDto::validation("Invalid ETL encoding"))?;
        if bytes.is_empty() || bytes.len() > MAX_CAPTURE_BYTES {
            return Err(ErrorDto::validation("ETL must contain 1 byte to 8 MiB"));
        }
        let root = app.path().app_data_dir().map_err(|_| fail("Application directory unavailable"))?;
        let root = local_files::checked_path(root.to_str().ok_or_else(|| fail("Invalid application directory"))?)?;
        if !local_files::existing(&root)?.is_dir() { return Err(fail("Invalid application directory")); }
        let dir = root.join(format!("capture-convert-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).map_err(|_| fail("Cannot create exclusive conversion directory"))?;
        let input = dir.join("input.etl");
        let output = dir.join("output.pcapng");
        let result = async {
            let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&input)
                .map_err(|_| fail("Cannot create ETL staging file"))?;
            file.write_all(&bytes).map_err(|_| fail("Cannot write ETL staging file"))?;
            file.sync_all().map_err(|_| fail("Cannot sync ETL staging file"))?;
            drop(file);
            drop(bytes);
            local_files::existing(&input)?;
            run(&dir, &args).await
        }.await;
        // Do not attempt cleanup when process termination is uncertain.
        if result.as_ref().err().is_some_and(|e| e.code == TERMINATION_UNKNOWN) {
            return result.map(|capture| Converted { capture, cleanup_warning: true });
        }
        let mut cleanup_warning = false;
        if local_files::existing(&dir).is_ok_and(|meta| meta.is_dir()) {
            for path in [&input, &output] {
                match fs::symlink_metadata(path) {
                    Ok(meta) if meta.is_file() && !local_files::is_link(&meta) => {
                        if fs::remove_file(path).is_err() { cleanup_warning = true; }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    _ => cleanup_warning = true,
                }
            }
            if fs::remove_dir(&dir).is_err() { cleanup_warning = true; }
        } else { cleanup_warning = true; }
        match result {
            Ok(capture) => Ok(Converted { capture, cleanup_warning }),
            Err(_) if cleanup_warning => Err(fail("Conversion failed and temporary cleanup was not confirmed")),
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
) -> Result<Converted, ErrorDto> {
    if data.len() > MAX_CAPTURE_BYTES.div_ceil(3) * 4 {
        return Err(ErrorDto::validation("ETL exceeds 8 MiB limit"));
    }
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict", message: "Capture import already running", retryable: true,
    })?;
    #[cfg(windows)]
    { etl::convert(app, data, mode, component_id).await }
    #[cfg(not(windows))]
    {
        let _ = (app, data, mode, component_id);
        Err(ErrorDto { code: "unsupported", message: "ETL conversion requires Windows Pktmon", retryable: false })
    }
}

#[cfg(test)]
mod conversion_tests {
    use super::*;
    #[test]
    fn only_fixed_paths_and_typed_options() {
        assert_eq!(converter_args(EtlMode::Packets, None).unwrap().join(" "), "etl2pcap input.etl --out output.pcapng");
        assert_eq!(converter_args(EtlMode::Drops, Some(42)).unwrap().join(" "), "etl2pcap input.etl --out output.pcapng --drop-only --component-id 42");
        assert!(converter_args(EtlMode::Packets, Some(0)).is_err());
    }
}
