use netstudio_core::ErrorDto;
use netstudio_platform::ping::{self, PingResult, PingStatus};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::State;
use tokio_util::sync::CancellationToken;

const SAMPLE_LIMIT: usize = 300;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PingRequest {
    target: IpAddr,
    count: Option<u32>,
    interval_ms: u64,
    timeout_ms: u64,
    authorized: bool,
}

impl PingRequest {
    fn validate(&self) -> Result<(), ErrorDto> {
        if !self.authorized
            || self.target.is_unspecified()
            || self.target.is_multicast()
            || matches!(self.target, IpAddr::V4(ip) if ip.is_broadcast())
            || self.count.is_some_and(|count| !(1..=1000).contains(&count))
            || !(1000..=10000).contains(&self.interval_ms)
            || !(1000..=5000).contains(&self.timeout_ms)
        {
            return Err(ErrorDto::validation(
                "Invalid ping target, permission or limits",
            ));
        }
        if !ping::available() {
            return Err(ErrorDto {
                code: "unsupported",
                message: "System ICMP adapter not installed",
                retryable: false,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    sequence: u64,
    result: PingResult,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingSnapshot {
    id: String,
    target: String,
    state: &'static str,
    count: Option<u32>,
    completed: u64,
    replies: u64,
    errors: u64,
    samples: VecDeque<Sample>,
}

impl PingSnapshot {
    fn record(&mut self, result: PingResult) {
        self.completed += 1;
        if result.status == PingStatus::Reply {
            self.replies += 1;
        }
        if result.status == PingStatus::Error {
            self.errors += 1;
        }
        if self.samples.len() == SAMPLE_LIMIT {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            sequence: self.completed,
            result,
        });
    }
}

struct Running {
    snapshot: PingSnapshot,
    cancel: CancellationToken,
}

#[derive(Clone, Default)]
pub struct PingState(Arc<Mutex<Option<Running>>>);

impl PingState {
    pub fn stop_on_exit(&self) {
        if let Ok(guard) = self.0.lock() {
            if let Some(job) = guard.as_ref() {
                job.cancel.cancel();
            }
        }
    }
}

fn unavailable() -> ErrorDto {
    ErrorDto {
        code: "internal",
        message: "Ping state unavailable",
        retryable: false,
    }
}

#[tauri::command]
pub fn ping_get(state: State<'_, PingState>) -> Result<Option<PingSnapshot>, ErrorDto> {
    Ok(state
        .0
        .lock()
        .map_err(|_| unavailable())?
        .as_ref()
        .map(|job| job.snapshot.clone()))
}

#[tauri::command]
pub fn ping_available() -> bool {
    ping::available()
}

#[tauri::command]
pub fn ping_cancel(id: String, state: State<'_, PingState>) -> Result<(), ErrorDto> {
    let mut guard = state.0.lock().map_err(|_| unavailable())?;
    let job = guard
        .as_mut()
        .filter(|job| job.snapshot.id == id)
        .ok_or(ErrorDto::validation("Unknown ping job"))?;
    if job.snapshot.state == "running" {
        job.snapshot.state = "cancelling";
        job.cancel.cancel();
    }
    Ok(())
}

#[tauri::command]
pub fn ping_start(request: PingRequest, state: State<'_, PingState>) -> Result<String, ErrorDto> {
    request.validate()?;
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    let state = state.inner().clone();
    {
        let mut guard = state.0.lock().map_err(|_| unavailable())?;
        if guard
            .as_ref()
            .is_some_and(|job| matches!(job.snapshot.state, "running" | "cancelling"))
        {
            return Err(ErrorDto {
                code: "conflict",
                message: "A ping job is already active",
                retryable: true,
            });
        }
        *guard = Some(Running {
            snapshot: PingSnapshot {
                id: id.clone(),
                target: request.target.to_string(),
                state: "running",
                count: request.count,
                completed: 0,
                replies: 0,
                errors: 0,
                samples: VecDeque::new(),
            },
            cancel: cancel.clone(),
        });
    }
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let mut terminal = "completed";
        let mut completed = 0u64;
        loop {
            let Some(result) = ping::probe(request.target, request.timeout_ms, &cancel).await
            else {
                terminal = "cancelled";
                break;
            };
            let failed = result.status == PingStatus::Error;
            {
                let Ok(mut guard) = state.0.lock() else {
                    return;
                };
                let Some(job) = guard.as_mut().filter(|job| job.snapshot.id == task_id) else {
                    return;
                };
                job.snapshot.record(result);
            }
            completed += 1;
            if failed {
                terminal = "failed";
                break;
            }
            if request
                .count
                .is_some_and(|count| completed >= u64::from(count))
            {
                break;
            }
            tokio::select! {
                biased;
                _ = cancel.cancelled() => { terminal = "cancelled"; break; }
                _ = tokio::time::sleep(Duration::from_millis(request.interval_ms)) => {}
            }
        }
        if let Ok(mut guard) = state.0.lock() {
            if let Some(job) = guard.as_mut().filter(|job| job.snapshot.id == task_id) {
                job.snapshot.state = if cancel.is_cancelled() {
                    "cancelled"
                } else {
                    terminal
                };
            }
        };
    });
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_samples_and_counters() {
        let mut snapshot = PingSnapshot {
            id: "test".into(),
            target: "127.0.0.1".into(),
            state: "running",
            count: None,
            completed: 0,
            replies: 0,
            errors: 0,
            samples: VecDeque::new(),
        };
        for _ in 0..301 {
            snapshot.record(PingResult {
                status: PingStatus::Reply,
                rtt_ms: Some(1.0),
            });
        }
        snapshot.record(PingResult {
            status: PingStatus::Error,
            rtt_ms: None,
        });
        assert_eq!(snapshot.completed, 302);
        assert_eq!(snapshot.replies, 301);
        assert_eq!(snapshot.errors, 1);
        assert_eq!(snapshot.samples.len(), 300);
        assert_eq!(snapshot.samples.front().unwrap().sequence, 3);
    }
}
