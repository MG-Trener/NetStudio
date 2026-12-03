#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adapt;
mod capture;
mod diagnostic_log;
mod diagnostics;
mod dns;
mod firewall;
mod ftp;
mod ftp_profiles;
mod local_files;
mod ping;
mod pktmon;
mod npcap;
mod profiles;
mod rdap;
mod remote;
mod speed;
mod subnet_ping;
mod trace;
mod whois;

use netstudio_application::Probe;
use netstudio_core::{ErrorDto, IpCalculation, ScanMode, ScanRequest};
use netstudio_storage::{Settings, Store, TerminalSettings};
use serde::Serialize;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{Manager, State};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Serialize)]
struct Job {
    id: String,
    state: &'static str,
    total: usize,
    results: Vec<Probe>,
    history_saved: bool,
    #[serde(skip)]
    counts: ScanCounts,
    #[serde(skip)]
    open_indices: Vec<usize>,
    #[serde(skip)]
    started: Instant,
    #[serde(skip)]
    elapsed_ms: u64,
    mode: ScanMode,
}
impl Job {
    fn push(&mut self, probe: Probe) {
        if probe.state == netstudio_application::ProbeState::Open {
            self.open_indices.push(self.results.len());
        }
        self.counts.add(&probe);
        self.results.push(probe);
    }
    fn rebuild_index(&mut self) {
        self.counts = ScanCounts::default();
        self.open_indices.clear();
        for (index, probe) in self.results.iter().enumerate() {
            self.counts.add(probe);
            if probe.state == netstudio_application::ProbeState::Open {
                self.open_indices.push(index);
            }
        }
    }
}
struct Running {
    job: Job,
    cancel: CancellationToken,
}
#[derive(Clone)]
struct AppState {
    store: Store,
    current: Arc<Mutex<Option<Running>>>,
}
fn busy() -> ErrorDto {
    ErrorDto {
        code: "conflict",
        message: "A scan is already active",
        retryable: true,
    }
}
fn internal() -> ErrorDto {
    ErrorDto {
        code: "internal",
        message: "Job state unavailable",
        retryable: false,
    }
}

#[tauri::command]
fn ip_calculate(input: String) -> Result<IpCalculation, ErrorDto> {
    if input.len() > 128 {
        return Err(ErrorDto::validation("Input is too long"));
    }
    netstudio_core::calculate(&input)
}
#[tauri::command]
fn ip_compare(
    first: String,
    second: String,
) -> Result<netstudio_core::subnet::Comparison, ErrorDto> {
    netstudio_core::subnet::compare(&first, &second)
}
#[tauri::command]
fn ip_contains(cidr: String, address: String) -> Result<bool, ErrorDto> {
    netstudio_core::subnet::contains(&cidr, &address)
}
#[tauri::command]
fn ip_split(cidr: String, prefix: u8) -> Result<netstudio_core::subnet::Subnets, ErrorDto> {
    netstudio_core::subnet::split(&cidr, prefix)
}
#[tauri::command]
fn capability_get() -> netstudio_platform::Capabilities {
    netstudio_platform::capabilities()
}
const SCAN_PAGE_SIZE: usize = 100;

#[derive(Clone, Default, Serialize)]
struct ScanCounts {
    open: usize,
    refused: usize,
    timeout: usize,
    unreachable: usize,
    unknown: usize,
}
impl ScanCounts {
    fn add(&mut self, probe: &Probe) {
        use netstudio_application::ProbeState;
        match &probe.state {
            ProbeState::Open => self.open += 1,
            ProbeState::Refused => self.refused += 1,
            ProbeState::Timeout => self.timeout += 1,
            ProbeState::Unreachable => self.unreachable += 1,
            ProbeState::Unknown => self.unknown += 1,
        }
    }
}

#[derive(Serialize)]
struct JobPage {
    id: String,
    state: &'static str,
    total: usize,
    completed: usize,
    counts: ScanCounts,
    results: Vec<Probe>,
    page: usize,
    page_count: usize,
    only_open: bool,
    history_saved: bool,
    elapsed_ms: u64,
    mode: ScanMode,
}

fn job_page(job: &Job, requested_page: usize, only_open: bool) -> JobPage {
    let matching = if only_open {
        job.open_indices.len()
    } else {
        job.results.len()
    };
    let page_count = matching.div_ceil(SCAN_PAGE_SIZE).max(1);
    let page = requested_page.min(page_count - 1);
    let first = page * SCAN_PAGE_SIZE;
    let results = if only_open {
        job.open_indices
            .iter()
            .skip(first)
            .take(SCAN_PAGE_SIZE)
            .filter_map(|&index| job.results.get(index))
            .cloned()
            .collect()
    } else {
        job.results
            .iter()
            .skip(first)
            .take(SCAN_PAGE_SIZE)
            .cloned()
            .collect()
    };
    JobPage {
        id: job.id.clone(),
        state: job.state,
        total: job.total,
        completed: job.results.len(),
        counts: job.counts.clone(),
        results,
        page,
        page_count,
        only_open,
        history_saved: job.history_saved,
        elapsed_ms: if matches!(job.state, "running" | "cancelling") {
            job.started.elapsed().as_millis() as u64
        } else {
            job.elapsed_ms
        },
        mode: job.mode,
    }
}

#[cfg(test)]
mod scan_page_tests {
    use super::*;
    use netstudio_application::ProbeState;

    #[test]
    fn pages_keep_global_counts_and_clamp_requested_page() {
        let mut job = Job {
            id: "fixture".into(),
            state: "completed",
            total: 250,
            results: (1..=250)
                .map(|port| Probe {
                    endpoint: format!("127.0.0.1:{port}"),
                    state: if port % 2 == 0 {
                        ProbeState::Open
                    } else {
                        ProbeState::Refused
                    },
                    elapsed_ms: 1,
                })
                .collect(),
            history_saved: true,
            counts: ScanCounts::default(),
            open_indices: Vec::new(),
            started: Instant::now(),
            elapsed_ms: 2500,
            mode: ScanMode::Standard,
        };
        job.rebuild_index();
        let all = job_page(&job, usize::MAX, false);
        assert_eq!(all.completed, 250);
        assert_eq!(all.page_count, 3);
        assert_eq!(all.page, 2);
        assert_eq!(all.results.len(), 50);
        assert_eq!(all.counts.open, 125);
        let open = job_page(&job, 1, true);
        assert_eq!(open.page_count, 2);
        assert_eq!(open.results.len(), 25);
        assert_eq!(open.counts.refused, 125);
        assert!(open.results.iter().all(|p| p.state == ProbeState::Open));
        assert_eq!(open.results[0].endpoint, "127.0.0.1:202");
    }

    #[test]
    fn empty_open_filter_keeps_valid_page() {
        let job = Job {
            id: "fixture".into(),
            state: "running",
            total: 1,
            results: Vec::new(),
            history_saved: false,
            counts: ScanCounts::default(),
            open_indices: Vec::new(),
            started: Instant::now(),
            elapsed_ms: 0,
            mode: ScanMode::Gentle,
        };
        let page = job_page(&job, 8, true);
        assert_eq!(page.page, 0);
        assert_eq!(page.page_count, 1);
        assert_eq!(page.completed, 0);
        assert!(page.results.is_empty());
    }
}

#[tauri::command]
fn job_get(
    page: usize,
    only_open: bool,
    state: State<'_, AppState>,
) -> Result<Option<JobPage>, ErrorDto> {
    Ok(state
        .current
        .lock()
        .map_err(|_| internal())?
        .as_ref()
        .map(|running| job_page(&running.job, page, only_open)))
}
#[tauri::command]
fn job_cancel(id: String, state: State<'_, AppState>) -> Result<(), ErrorDto> {
    let mut guard = state.current.lock().map_err(|_| internal())?;
    let running = guard
        .as_mut()
        .filter(|running| running.job.id == id)
        .ok_or(ErrorDto::validation("Unknown job"))?;
    if running.job.state == "running" {
        running.job.state = "cancelling";
        running.cancel.cancel();
    }
    Ok(())
}
#[tauri::command]
async fn port_scan_start(
    request: ScanRequest,
    state: State<'_, AppState>,
) -> Result<String, ErrorDto> {
    let endpoints = request.validate()?;
    let state = state.inner().clone();
    let id = uuid::Uuid::new_v4().to_string();
    let token = CancellationToken::new();
    let job = Job {
        id: id.clone(),
        state: "running",
        total: endpoints.len(),
        results: Vec::new(),
        history_saved: false,
        counts: ScanCounts::default(),
        open_indices: Vec::new(),
        started: Instant::now(),
        elapsed_ms: 0,
        mode: request.mode,
    };
    {
        let mut guard = state.current.lock().map_err(|_| internal())?;
        if guard
            .as_ref()
            .is_some_and(|running| matches!(running.job.state, "running" | "cancelling" | "saving"))
        {
            return Err(busy());
        }
        *guard = Some(Running {
            job: job.clone(),
            cancel: token.clone(),
        });
    }
    let store = state.store.clone();
    let initial_id = id.clone();
    let initial =
        serde_json::json!({"endpoints":endpoints,"total":job.total,"results":[]}).to_string();
    // Publish a worker before the first await. Dropping the IPC future
    // during initial persistence must not strand the registered job.
    let (ack, reply) = tokio::sync::oneshot::channel();
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let persisted =
            tokio::task::spawn_blocking(move || store.save_job(&initial_id, "running", &initial))
                .await;
        if !matches!(persisted, Ok(Ok(()))) {
            if let Ok(mut guard) = state.current.lock() {
                if let Some(running) = guard.as_mut().filter(|r| r.job.id == task_id) {
                    running.job.state = "failed";
                    running.job.elapsed_ms = running.job.started.elapsed().as_millis() as u64;
                }
            }
            let _ = ack.send(Err(ErrorDto::storage()));
            return;
        }
        if ack.send(Ok(())).is_err() {
            // Caller disappeared before initial acknowledgement. Do not
            // launch probes; the existing worker finalizes cancellation.
            token.cancel();
        }
        let progress_state = state.current.clone();
        let progress_id = task_id.clone();
        let outcome = netstudio_application::scan_with_mode(
            endpoints,
            Duration::from_millis(request.timeout_ms),
            request.mode,
            token.clone(),
            move |probe| {
                if let Ok(mut guard) = progress_state.lock() {
                    if let Some(running) = guard
                        .as_mut()
                        .filter(|running| running.job.id == progress_id)
                    {
                        running.job.push(probe.clone());
                    }
                }
            },
        )
        .await;
        let (terminal, snapshot) = {
            let Ok(mut guard) = state.current.lock() else {
                return;
            };
            let Some(running) = guard.as_mut().filter(|running| running.job.id == task_id) else {
                return;
            };
            let terminal = if outcome.failed {
                "failed"
            } else if outcome.cancelled || token.is_cancelled() {
                "cancelled"
            } else {
                "completed"
            };
            running.job.elapsed_ms = running.job.started.elapsed().as_millis() as u64;
            running.job.state = "saving";
            running.job.results = outcome.results;
            running.job.rebuild_index();
            let snapshot =
                serde_json::json!({"total":running.job.total,"results":running.job.results})
                    .to_string();
            (terminal, snapshot)
        };
        let store = state.store.clone();
        let save_id = task_id.clone();
        let saved = matches!(
            tokio::task::spawn_blocking(move || store.save_job(&save_id, terminal, &snapshot))
                .await,
            Ok(Ok(()))
        );
        if let Ok(mut guard) = state.current.lock() {
            if let Some(running) = guard.as_mut().filter(|running| running.job.id == task_id) {
                running.job.state = terminal;
                running.job.history_saved = saved;
            }
        };
    });
    reply.await.map_err(|_| internal())??;
    Ok(id)
}
#[tauri::command]
async fn job_list(state: State<'_, AppState>) -> Result<Vec<serde_json::Value>, ErrorDto> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || store.history())
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())
}
#[tauri::command]
async fn settings_get(state: State<'_, AppState>) -> Result<Settings, ErrorDto> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || store.settings())
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())
}
#[tauri::command]
async fn settings_update(settings: Settings, state: State<'_, AppState>) -> Result<(), ErrorDto> {
    if !matches!(settings.locale.as_str(), "ru" | "en")
        || !matches!(settings.theme.as_str(), "system" | "light" | "dark")
    {
        return Err(ErrorDto::validation("Unsupported locale or theme"));
    }
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || store.save_settings(&settings))
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())
}

#[tauri::command]
async fn terminal_settings_get(state: State<'_, AppState>) -> Result<TerminalSettings, ErrorDto> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || store.terminal_settings())
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())
}

#[tauri::command]
async fn terminal_settings_update(
    settings: TerminalSettings,
    state: State<'_, AppState>,
) -> Result<(), ErrorDto> {
    if !settings.valid() {
        return Err(ErrorDto::validation("Unsupported terminal preference"));
    }
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || store.save_terminal_settings(&settings))
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())
}

fn main() {
    tauri::Builder::default()
        .manage(ping::PingState::default())
        .manage(pktmon::PktmonState::default())
        .manage(npcap::NpcapState::default())
        .manage(capture::CaptureState::default())
        .manage(subnet_ping::SubnetPingState::default())
        .manage(diagnostics::DiagnosticsState::default())
        .manage(dns::DnsState::default())
        .manage(rdap::RdapState::default())
        .manage(whois::WhoisState::default())
        .manage(trace::TraceState::default())
        .manage(speed::SpeedState::default())
        .manage(remote::RemoteState::default())
        .manage(ftp::FtpState::default())
        .manage(ftp_profiles::FtpProfileState::default())
        .manage(profiles::ProfileState::default())
        .manage(adapt::AdaptState::default())
        .manage(firewall::FirewallState::default())
        .manage(adapt::discovery::DiscoveryState::default())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let log = diagnostic_log::LogState::new(dir.join("logs"));
            let crash = log.clone();
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                crash.event("application", "error", 0, "panic");
                previous(info);
            }));
            app.manage(log.clone());
            let store = Store::initialize(&dir.join("netstudio.db"))
                .map_err(|_| std::io::Error::other("Unable to initialize NetStudio storage"))?;
            log.event("application", "ok", 0, "none");
            app.manage(AppState {
                store,
                current: Arc::new(Mutex::new(None)),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            diagnostic_log::diagnostic_event,
            diagnostic_log::diagnostic_status,
            diagnostic_log::diagnostic_enable,
            diagnostic_log::diagnostic_report,
            diagnostic_log::diagnostic_clear,
            ip_calculate,
            ip_compare,
            ip_contains,
            ip_split,
            capability_get,
            job_get,
            job_cancel,
            port_scan_start,
            job_list,
            settings_get,
            settings_update,
            terminal_settings_get,
            terminal_settings_update,
            ping::ping_available,
            ping::ping_get,
            ping::ping_start,
            ping::ping_cancel,
            subnet_ping::subnet_ping_start,
            subnet_ping::subnet_ping_get,
            subnet_ping::subnet_ping_cancel,
            diagnostics::diagnostics_read,
            npcap::npcap_status,
            npcap::npcap_observe,
            npcap::npcap_cancel,
            pktmon::pktmon_inventory,
            pktmon::pktmon_prepare,
            capture::capture_parse,
            capture::capture_import_begin,
            capture::capture_import_append,
            capture::capture_import_finish,
            capture::capture_import_abort,
            capture::capture_page,
            capture::capture_packet,
            capture::capture_stream,
            capture::capture_clear,
            capture::capture_lab_analyze,
            capture::capture_convert_etl,
            firewall::firewall_inventory,
            firewall::firewall_plan,
            adapt::adapt_inventory,
            adapt::adapt_plan,
            adapt::preparation::network_prepare,
            adapt::preparation::network_preparation_get,
            adapt::preparation::network_preparation_review,
            adapt::preparation::network_preparation_discard,
            adapt::discovery::discovery_start,
            adapt::discovery::discovery_get,
            adapt::discovery::discovery_cancel,
            dns::dns_lookup,
            rdap::rdap_lookup,
            whois::whois_lookup,
            whois::whois_import,
            trace::trace_available,
            trace::trace_get,
            trace::trace_start,
            trace::trace_cancel,
            speed::speed_start,
            speed::speed_get,
            speed::speed_cancel,
            ftp::ftp_action,
            ftp::ftp_cancel,
            ftp::ftp_transfer_progress,
            ftp_profiles::ftp_profiles_list,
            ftp_profiles::ftp_profile_create,
            ftp_profiles::ftp_profile_update,
            ftp_profiles::ftp_profile_delete,
            ftp_profiles::ftp_connect_saved,
            remote::ssh_fingerprint,
            remote::ssh_connect,
            remote::ssh_disconnect,
            remote::ssh_status,
            remote::sftp_list,
            remote::sftp_preview,
            remote::mutations::sftp_mutate,
            remote::editor::sftp_editor_open,
            remote::editor::sftp_editor_save,
            remote::search::remote_search_start,
            remote::search::remote_search_get,
            remote::search::remote_search_cancel,
            remote::monitor::remote_monitor_snapshot,
            remote::services::remote_services_list,
            remote::services::remote_service_status,
            remote::services::remote_service_journal,
            remote::services::remote_service_action,
            remote::tail::remote_tail_read,
            remote::tail::remote_log_filter,
            local_files::local_home,
            local_files::local_list,
            local_files::local_mutate,
            remote::transfer::sftp_transfer_start,
            remote::transfer::sftp_transfer_get,
            remote::transfer::sftp_transfer_cancel,
            remote::ssh_terminal_open,
            remote::ssh_terminal_exchange,
            remote::ssh_terminal_close,
            profiles::ssh_profiles_list,
            profiles::ssh_profile_create,
            profiles::ssh_profile_update,
            profiles::ssh_profile_delete,
            profiles::ssh_connect_saved
        ])
        .build(tauri::generate_context!())
        .expect("NetStudio startup failed")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
                app.state::<diagnostic_log::LogState>()
                    .event("application", "closed", 0, "none");
                app.state::<ping::PingState>().stop_on_exit();
                app.state::<subnet_ping::SubnetPingState>().stop_on_exit();
                app.state::<trace::TraceState>().stop_on_exit();
                app.state::<speed::SpeedState>().stop_on_exit();
                app.state::<adapt::discovery::DiscoveryState>()
                    .stop_on_exit();
                app.state::<remote::RemoteState>().stop_on_exit();
                app.state::<ftp::FtpState>().stop_on_exit();
                app.state::<capture::CaptureState>().stop_on_exit();
                app.state::<npcap::NpcapState>().stop_on_exit();
                let state = app.state::<AppState>();
                if let Ok(guard) = state.current.lock() {
                    if let Some(running) = guard.as_ref() {
                        running.cancel.cancel();
                    }
                };
            }
        });
}
