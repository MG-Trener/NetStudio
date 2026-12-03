use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::State;
const LIMIT: u64 = 2 * 1024 * 1024;
fn channel() -> &'static str {
    match option_env!("NETSTUDIO_BUILD_CHANNEL") {
        Some("locked-preview") => "locked-preview",
        Some("locked-offline-preview") => "locked-offline-preview",
        _ => "local-preview",
    }
}
const BUILD: &str = match option_env!("NETSTUDIO_BUILD_SHA") {
    Some(v) => v,
    None => "local-unknown",
};
#[derive(Clone)]
pub struct LogState(Arc<Mutex<Log>>, Arc<AtomicU64>);
struct Log {
    dir: PathBuf,
    enabled: bool,
    session: String,
    failed: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    path: String,
    build: &'static str,
    version: &'static str,
    failed: bool,
    dropped_events: u64,
    channel: &'static str,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Input {
    command: String,
    phase: String,
    elapsed_ms: u64,
    code: String,
}
fn allowed(s: &str) -> bool {
    matches!(
        s,
        "ip_calculate"
            | "ip_compare"
            | "ip_contains"
            | "ip_split"
            | "capability_get"
            | "job_get"
            | "job_cancel"
            | "port_scan_start"
            | "job_list"
            | "settings_get"
            | "settings_update"
            | "ping_available"
            | "ping_get"
            | "ping_start"
            | "ping_cancel"
            | "diagnostics_read"
            | "npcap_status"
            | "npcap_observe"
            | "npcap_cancel"
            | "pktmon_inventory"
            | "pktmon_prepare"
            | "capture_parse"
            | "capture_import_begin"
            | "capture_import_append"
            | "capture_import_finish"
            | "capture_import_abort"
            | "capture_page"
            | "capture_packet"
            | "capture_stream"
            | "capture_clear"
            | "capture_lab_analyze"
            | "capture_convert_etl"
            | "firewall_inventory"
            | "firewall_plan"
            | "adapt_inventory"
            | "adapt_plan"
            | "network_prepare"
            | "network_preparation_get"
            | "network_preparation_review"
            | "network_preparation_discard"
            | "discovery_start"
            | "discovery_get"
            | "discovery_cancel"
            | "dns_lookup"
            | "rdap_lookup"
            | "whois_lookup"
            | "whois_import"
            | "trace_available"
            | "trace_get"
            | "trace_start"
            | "trace_cancel"
            | "speed_start"
            | "speed_get"
            | "speed_cancel"
            | "ftp_action"
            | "ftp_cancel"
            | "ftp_transfer_progress"
            | "ftp_profiles_list"
            | "ftp_profile_create"
            | "ftp_profile_update"
            | "ftp_profile_delete"
            | "ftp_connect_saved"
            | "ssh_fingerprint"
            | "ssh_connect"
            | "ssh_disconnect"
            | "ssh_status"
            | "sftp_list"
            | "sftp_preview"
            | "sftp_mutate"
            | "sftp_editor_open"
            | "sftp_editor_save"
            | "remote_search_start"
            | "remote_search_get"
            | "remote_search_cancel"
            | "subnet_ping_start"
            | "subnet_ping_get"
            | "subnet_ping_cancel"
            | "remote_monitor_snapshot"
            | "remote_services_list"
            | "remote_service_status"
            | "remote_service_journal"
            | "remote_service_action"
            | "remote_tail_read"
            | "remote_log_filter"
            | "local_home"
            | "local_list"
            | "local_mutate"
            | "sftp_transfer_start"
            | "sftp_transfer_get"
            | "sftp_transfer_cancel"
            | "ssh_terminal_open"
            | "ssh_terminal_exchange"
            | "ssh_terminal_close"
            | "ssh_profiles_list"
            | "ssh_profile_create"
            | "ssh_profile_update"
            | "ssh_profile_delete"
            | "ssh_connect_saved"
            | "terminal_settings_get"
            | "terminal_settings_update"
            | "frontend"
            | "application"
    )
}
fn phase(s: &str) -> &'static str {
    match s {
        "start" => "start",
        "ok" => "ok",
        "error" => "error",
        "running" => "running",
        "completed" => "completed",
        "failed" => "failed",
        "cancelled" => "cancelled",
        "limited" => "limited",
        "closed" => "closed",
        "saved" => "saved",
        "uncertain" => "uncertain",
        "interrupted" => "interrupted",
        "cancelling" => "cancelling",
        "saving" => "saving",
        _ => "unknown",
    }
}
fn code(s: &str) -> &'static str {
    match s {
        "validation" => "validation",
        "storage" => "storage",
        "busy" => "busy",
        "conflict" => "conflict",
        "timeout" => "timeout",
        "cancelled" => "cancelled",
        "unsupported" => "unsupported",
        "connect" => "connect",
        "connect_refused" => "connect_refused",
        "connect_timeout" => "connect_timeout",
        "ssh" => "ssh",
        "sftp" => "sftp",
        "auth" => "auth",
        "authentication" => "authentication",
        "private_key" => "private_key",
        "key_authentication" => "key_authentication",
        "terminal_connect" => "terminal_connect",
        "host_key" => "host_key",
        "host_key_mismatch" => "host_key_mismatch",
        "disconnected" => "disconnected",
        "permission" => "permission",
        "permissions" => "permissions",
        "internal" => "internal",
        "diagnostics_failed" => "diagnostics_failed",
        "network" => "network",
        "clock" => "clock",
        "rate_limit" => "rate_limit",
        "http_status" => "http_status",
        "invalid_output" => "invalid_output",
        "output_limit" => "output_limit",
        "conversion_failed" => "conversion_failed",
        "conversion_termination_unknown" => "conversion_termination_unknown",
        "local_file" => "local_file",
        "ftp_failed" => "ftp_failed",
        "ftp_tls" => "ftp_tls",
        "transfer" => "transfer",
        "publish" => "publish",
        "source_changed" => "source_changed",
        "exists" => "exists",
        "integrity" => "integrity",
        "credential" => "credential",
        "vault" => "vault",
        "none" => "none",
        "panic" => "panic",
        "ui_error" => "ui_error",
        "unhandled_rejection" => "unhandled_rejection",
        _ => "other",
    }
}
// Reconstruct an allowlisted event from disk instead of exporting raw
// text. Invalid/truncated/foreign records are omitted and counted.
fn safe_build(value: &str) -> bool {
    value == "local-unknown" || (value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn safe_event(line: &str) -> Option<serde_json::Value> {
    if line.len() > 2048 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let command = v["command"].as_str()?;
    let build = v["build"].as_str()?;
    let session = uuid::Uuid::parse_str(v["session"].as_str()?).ok()?;
    let version = v["version"].as_str()?;
    if !allowed(command)
        || !safe_build(build)
        || session.is_nil()
        || version.is_empty()
        || version.len() > 32
        || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        return None;
    }
    let os = match v["os"].as_str()? {
        "windows" => "windows",
        "linux" => "linux",
        _ => "other",
    };
    let arch = match v["arch"].as_str()? {
        "x86_64" => "x86_64",
        "aarch64" => "aarch64",
        _ => "other",
    };
    let channel = match v["channel"].as_str() {
        Some("locked-preview") => "locked-preview",
        Some("locked-offline-preview") => "locked-offline-preview",
        _ => "local-preview",
    };
    Some(serde_json::json!({
        "schema":2,"utcMs":v["utcMs"].as_u64()?,"session":session,"build":build,
        "version":version,"channel":channel,"os":os,"arch":arch,"command":command,
        "phase":phase(v["phase"].as_str()?),"elapsedMs":v["elapsedMs"].as_u64()?.min(3_600_000),
        "code":code(v["code"].as_str()?)
    }))
}

fn regular_log(path: &std::path::Path) -> std::io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && !crate::local_files::is_link(&m) => Ok(true),
        Ok(_) => Err(std::io::Error::other("Unexpected log file type")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
impl Log {
    fn path(&self) -> PathBuf {
        self.dir.join("netstudio-diagnostics.jsonl")
    }
    fn record(&mut self, command: &str, state: &str, elapsed: u64, err: &str) {
        if !self.enabled || !allowed(command) {
            return;
        }
        let result = (|| -> std::io::Result<()> {
            crate::local_files::existing(&self.dir)
                .map_err(|_| std::io::Error::other("Invalid log directory"))?;
            let path = self.path();
            regular_log(&path)?;
            let utc = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|v| v.as_millis() as u64)
                .unwrap_or(0);
            let event = serde_json::json!({"utcMs":utc,"session":self.session,"build":BUILD,"channel":channel(),"schema":2,"version":env!("CARGO_PKG_VERSION"),"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"command":command,"phase":phase(state),"elapsedMs":elapsed.min(3_600_000),"code":code(err)});
            let mut bytes = serde_json::to_vec(&event).map_err(std::io::Error::other)?;
            bytes.push(b'\n');
            if fs::metadata(&path).map(|v| v.len()).unwrap_or(0) + bytes.len() as u64 > LIMIT {
                let previous = self.dir.join("netstudio-diagnostics.previous.jsonl");
                if regular_log(&previous)? {
                    fs::remove_file(&previous)?;
                }
                fs::rename(&path, previous)?;
            }
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?
                .write_all(&bytes)
        })();
        if result.is_err() {
            self.failed = true;
        }
    }
}
impl LogState {
    pub fn new(dir: PathBuf) -> Self {
        let failed = fs::create_dir_all(&dir).is_err();
        let s = Self(
            Arc::new(Mutex::new(Log {
                dir,
                enabled: true,
                session: uuid::Uuid::new_v4().to_string(),
                failed,
            })),
            Arc::new(AtomicU64::new(0)),
        );
        s.event("application", "start", 0, "none");
        s
    }
    pub fn event(&self, command: &str, state: &str, elapsed: u64, err: &str) {
        if !allowed(command) {
            return;
        }
        if let Ok(mut g) = self.0.try_lock() {
            g.record(command, state, elapsed, err);
        } else {
            let _ = self
                .1
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                    Some(n.saturating_add(1))
                });
        }
    }
}
#[tauri::command]
pub fn diagnostic_event(input: Input, state: State<'_, LogState>) {
    state.event(&input.command, &input.phase, input.elapsed_ms, &input.code);
}
#[tauri::command]
pub fn diagnostic_status(state: State<'_, LogState>) -> Result<Status, ErrorDto> {
    let g = state.0.lock().map_err(|_| ErrorDto::storage())?;
    Ok(Status {
        enabled: g.enabled,
        path: g.path().to_string_lossy().into_owned(),
        build: BUILD,
        version: env!("CARGO_PKG_VERSION"),
        failed: g.failed,
        dropped_events: state.1.load(Ordering::Relaxed),
        channel: channel(),
    })
}
#[tauri::command]
pub fn diagnostic_enable(enabled: bool, state: State<'_, LogState>) -> Result<(), ErrorDto> {
    state.0.lock().map_err(|_| ErrorDto::storage())?.enabled = enabled;
    Ok(())
}
#[tauri::command]
pub fn diagnostic_report(state: State<'_, LogState>) -> Result<String, ErrorDto> {
    let g = state.0.lock().map_err(|_| ErrorDto::storage())?;
    crate::local_files::existing(&g.dir)?;
    let mut events = String::new();
    let mut omitted = 0u64;
    let mut read_failed = false;
    for name in [
        "netstudio-diagnostics.previous.jsonl",
        "netstudio-diagnostics.jsonl",
    ] {
        let path = g.dir.join(name);
        match regular_log(&path) {
            Ok(false) => continue,
            Err(_) => {
                read_failed = true;
                continue;
            }
            Ok(true) => {}
        }
        let mut bytes = Vec::new();
        if fs::File::open(&path)
            .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
            .is_err()
        {
            read_failed = true;
            continue;
        }
        if bytes.len() as u64 > LIMIT {
            read_failed = true;
            bytes.truncate(LIMIT as usize);
        }
        for line in bytes.split_inclusive(|b| *b == b'\n') {
            let event = if line.ends_with(b"\n") {
                std::str::from_utf8(line).ok().and_then(safe_event)
            } else {
                None
            };
            if let Some(event) = event {
                let encoded = event.to_string();
                if events.len() + encoded.len() + 1 > (2 * LIMIT) as usize {
                    omitted += 1;
                    continue;
                }
                events.push_str(&encoded);
                events.push('\n');
            } else {
                omitted += 1;
            }
        }
    }
    let mut report = serde_json::json!({
        "kind":"report_metadata","schema":2,"build":BUILD,"version":env!("CARGO_PKG_VERSION"),"channel":channel(),
        "session":g.session,"loggingEnabled":g.enabled,"writeFailed":g.failed,
        "droppedEvents":state.1.load(Ordering::Relaxed),
        "exportOmittedRecords":omitted,"exportReadFailed":read_failed
    })
    .to_string();
    report.push('\n');
    report.push_str(&events);
    Ok(report)
}
#[tauri::command]
pub fn diagnostic_clear(state: State<'_, LogState>) -> Result<(), ErrorDto> {
    let g = state.0.lock().map_err(|_| ErrorDto::storage())?;
    crate::local_files::existing(&g.dir)?;
    for name in [
        "netstudio-diagnostics.jsonl",
        "netstudio-diagnostics.previous.jsonl",
    ] {
        let path = g.dir.join(name);
        if !regular_log(&path).map_err(|_| ErrorDto::storage())? {
            continue;
        }
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(ErrorDto::storage()),
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_reconstructs_only_known_fields() {
        let line = r#"{"utcMs":123,"session":"00112233-4455-6677-8899-aabbccddeeff","build":"local-unknown","version":"0.1.0","os":"windows","arch":"x86_64","command":"ssh_connect","phase":"secret","elapsedMs":10,"code":"secret","password":"secret","target":"192.168.50.3"}"#;
        let event = safe_event(line).unwrap();
        let output = event.to_string();
        assert!(!output.contains("secret"));
        assert!(!output.contains("192.168.50.3"));
        assert_eq!(event["phase"], "unknown");
        assert_eq!(event["code"], "other");
        assert!(safe_event(&line.replace("local-unknown", "secret")).is_none());
        assert!(safe_event("{invalid").is_none());
    }
    #[test]
    fn redaction() {
        assert!(!allowed("password=secret"));
        assert_eq!(code("secret"), "other");
        assert_eq!(phase("secret"), "unknown");
    }
}
