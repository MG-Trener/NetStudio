use netstudio_core::ErrorDto;
use netstudio_platform::trace::{self, Trace};
use serde::{Deserialize, Serialize};
use std::{
    net::IpAddr,
    sync::{Arc, Mutex},
};
use tauri::State;
use tokio_util::sync::CancellationToken;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    target: IpAddr,
    max_hops: u8,
    authorized: bool,
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    id: String,
    target: String,
    state: &'static str,
    result: Option<Trace>,
}

struct Running {
    snapshot: Snapshot,
    cancel: CancellationToken,
}

#[derive(Clone, Default)]
pub struct TraceState(Arc<Mutex<Option<Running>>>);

fn unavailable() -> ErrorDto {
    ErrorDto {
        code: "internal",
        message: "Trace job unavailable",
        retryable: false,
    }
}

impl TraceState {
    pub fn stop_on_exit(&self) {
        if let Ok(guard) = self.0.lock() {
            if let Some(job) = guard.as_ref() {
                job.cancel.cancel();
            }
        }
    }
}

#[tauri::command]
pub fn trace_available() -> bool {
    trace::available()
}

#[tauri::command]
pub fn trace_get(state: State<'_, TraceState>) -> Result<Option<Snapshot>, ErrorDto> {
    let guard = state.0.lock().map_err(|_| unavailable())?;
    Ok(guard.as_ref().map(|job| job.snapshot.clone()))
}

#[tauri::command]
pub fn trace_cancel(id: String, state: State<'_, TraceState>) -> Result<(), ErrorDto> {
    let mut guard = state.0.lock().map_err(|_| unavailable())?;
    let job = guard
        .as_mut()
        .filter(|job| job.snapshot.id == id)
        .ok_or(ErrorDto::validation("Unknown trace job"))?;
    if job.snapshot.state == "running" {
        job.snapshot.state = "cancelling";
        job.cancel.cancel();
    }
    Ok(())
}

#[tauri::command]
pub fn trace_start(request: Request, state: State<'_, TraceState>) -> Result<String, ErrorDto> {
    if !request.authorized
        || !(1..=20).contains(&request.max_hops)
        || request.target.is_unspecified()
        || request.target.is_multicast()
        || matches!(request.target, IpAddr::V4(ip) if ip.is_broadcast())
    {
        return Err(ErrorDto::validation(
            "Confirm authorized unicast target and 1–20 hops",
        ));
    }
    if !trace::available() {
        return Err(ErrorDto {
            code: "unsupported",
            message: "System traceroute adapter not installed",
            retryable: false,
        });
    }
    let id = uuid::Uuid::new_v4().to_string();
    let state = state.inner().clone();
    let cancel = CancellationToken::new();
    {
        let mut guard = state.0.lock().map_err(|_| unavailable())?;
        if guard
            .as_ref()
            .is_some_and(|job| matches!(job.snapshot.state, "running" | "cancelling"))
        {
            return Err(ErrorDto {
                code: "conflict",
                message: "A trace is already active",
                retryable: true,
            });
        }
        *guard = Some(Running {
            snapshot: Snapshot {
                id: id.clone(),
                target: request.target.to_string(),
                state: "running",
                result: None,
            },
            cancel: cancel.clone(),
        });
    }
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let result = trace::run(request.target, request.max_hops, &cancel).await;
        if let Ok(mut guard) = state.0.lock() {
            if let Some(job) = guard.as_mut().filter(|job| job.snapshot.id == task_id) {
                job.snapshot.state = if cancel.is_cancelled() {
                    "cancelled"
                } else {
                    result.state
                };
                job.snapshot.result = Some(result);
            }
        };
    });
    Ok(id)
}
