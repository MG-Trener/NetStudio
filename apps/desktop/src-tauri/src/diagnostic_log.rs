use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::State;
const LIMIT: u64 = 2 * 1024 * 1024;
const CHANNEL: &str = match option_env!("NETSTUDIO_BUILD_CHANNEL") {
    Some("locked-preview") => "locked-preview",
    Some("locked-offline-preview") => "locked-offline-preview",
    _ => "local-preview",
};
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
impl Log {
    fn path(&self) -> PathBuf {
        self.dir.join("netstudio-diagnostics.jsonl")
    }
    fn record(&mut self, command: &str, state: &str, elapsed: u64, err: &str) {
        if !self.enabled || !allowed(command) {
            return;
        }
        let result = (|| -> std::io::Result<()> {
            let path = self.path();
            let utc = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|v| v.as_millis() as u64)
                .unwrap_or(0);
            let event = serde_json::json!({"utcMs":utc,"session":self.session,"build":BUILD,"channel":CHANNEL,"schema":2,"version":env!("CARGO_PKG_VERSION"),"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"command":command,"phase":phase(state),"elapsedMs":elapsed.min(3_600_000),"code":code(err)});
            let mut bytes = serde_json::to_vec(&event).map_err(std::io::Error::other)?;
            bytes.push(b'\n');
            if fs::metadata(&path).map(|v| v.len()).unwrap_or(0) + bytes.len() as u64 > LIMIT {
                let previous = self.dir.join("netstudio-diagnostics.previous.jsonl");
                if previous.exists() {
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
        let s = Self(Arc::new(Mutex::new(Log {
            dir,
            enabled: true,
            session: uuid::Uuid::new_v4().to_string(),
            failed,
        })), Arc::new(AtomicU64::new(0)));
        s.event("application", "start", 0, "none");
        s
    }
    pub fn event(&self, command: &str, state: &str, elapsed: u64, err: &str) {
        if !allowed(command) { return; }
        if let Ok(mut g) = self.0.try_lock() {
            g.record(command, state, elapsed, err);
        } else {
            let _ = self.1.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(n.saturating_add(1)));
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
        failed: g.failed,
        dropped_events: state.1.load(Ordering::Relaxed),
        channel: CHANNEL,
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
    // Export metadata is not a regular event. Existing logs may include
    // earlier sessions/builds. This counter covers current process contention
    // only; frontend poll coalescing and disk failures are distinct.
    let mut report = serde_json::json!({
        "kind":"report_metadata","schema":2,"build":BUILD,"channel":CHANNEL,
        "session":g.session,"loggingEnabled":g.enabled,"writeFailed":g.failed,
        "droppedEvents":state.1.load(Ordering::Relaxed)
    }).to_string();
    report.push('\n');
    for name in [
        "netstudio-diagnostics.previous.jsonl",
        "netstudio-diagnostics.jsonl",
    ] {
        match fs::File::open(g.dir.join(name)) {
            Ok(file) => {
                file.take(LIMIT)
                    .read_to_string(&mut report)
                    .map_err(|_| ErrorDto::storage())?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(ErrorDto::storage()),
        }
    }
    Ok(report)
}
#[tauri::command]
pub fn diagnostic_clear(state: State<'_, LogState>) -> Result<(), ErrorDto> {
    let g = state.0.lock().map_err(|_| ErrorDto::storage())?;
    for name in [
        "netstudio-diagnostics.jsonl",
        "netstudio-diagnostics.previous.jsonl",
    ] {
        match fs::remove_file(g.dir.join(name)) {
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
    fn redaction() {
        assert!(!allowed("password=secret"));
        assert_eq!(code("secret"), "other");
        assert_eq!(phase("secret"), "unknown");
    }
}
