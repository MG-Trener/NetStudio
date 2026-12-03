//! Explicit, bounded IPv4 discovery. An unanswered probe never proves an address free.
use netstudio_core::ErrorDto;
use netstudio_platform::ping::{self, PingResult};
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
};
use tauri::State;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    cidr: String,
    authorized: bool,
}
fn targets(request: &Request) -> Result<Vec<Ipv4Addr>, ErrorDto> {
    let invalid = || ErrorDto::validation("Enter an authorized private IPv4 subnet /24–/30");
    if !request.authorized || request.cidr.len() > 32 {
        return Err(invalid());
    }
    let (ip, prefix) = request.cidr.split_once('/').ok_or_else(invalid)?;
    let ip: Ipv4Addr = ip.parse().map_err(|_| invalid())?;
    let prefix: u32 = prefix.parse().map_err(|_| invalid())?;
    if !(24..=30).contains(&prefix) || !ip.is_private() {
        return Err(invalid());
    }
    let mask = u32::MAX << (32 - prefix);
    let network = u32::from(ip) & mask;
    let broadcast = network | !mask;
    if !Ipv4Addr::from(network).is_private() || !Ipv4Addr::from(broadcast).is_private() {
        return Err(invalid());
    }
    Ok((network + 1..broadcast).map(Ipv4Addr::from).collect())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    ip: String,
    result: PingResult,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    id: String,
    cidr: String,
    total: usize,
    state: &'static str,
    rows: Vec<Row>,
}
struct Job {
    snapshot: Snapshot,
    cancel: CancellationToken,
}
#[derive(Clone, Default)]
pub struct SubnetPingState(Arc<Mutex<Option<Job>>>);
impl SubnetPingState {
    pub fn stop_on_exit(&self) {
        if let Ok(guard) = self.0.lock() {
            if let Some(job) = guard.as_ref() {
                job.cancel.cancel();
            }
        }
    }
}
fn unavailable() -> ErrorDto {
    ErrorDto::validation("Subnet discovery state unavailable")
}
#[tauri::command]
pub fn subnet_ping_get(state: State<'_, SubnetPingState>) -> Result<Option<Snapshot>, ErrorDto> {
    Ok(state
        .0
        .lock()
        .map_err(|_| unavailable())?
        .as_ref()
        .map(|job| job.snapshot.clone()))
}
#[tauri::command]
pub fn subnet_ping_cancel(id: String, state: State<'_, SubnetPingState>) -> Result<(), ErrorDto> {
    let mut guard = state.0.lock().map_err(|_| unavailable())?;
    let job = guard
        .as_mut()
        .filter(|job| job.snapshot.id == id)
        .ok_or_else(unavailable)?;
    if job.snapshot.state == "running" {
        job.snapshot.state = "cancelling";
        job.cancel.cancel();
    }
    Ok(())
}
#[tauri::command]
pub fn subnet_ping_start(
    request: Request,
    state: State<'_, SubnetPingState>,
) -> Result<String, ErrorDto> {
    let ips = targets(&request)?;
    if !ping::available() {
        return Err(ErrorDto::validation("System ICMP adapter unavailable"));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    let state = state.inner().clone();
    {
        let mut guard = state.0.lock().map_err(|_| unavailable())?;
        if guard
            .as_ref()
            .is_some_and(|job| matches!(job.snapshot.state, "running" | "cancelling"))
        {
            return Err(ErrorDto::validation("Subnet discovery already active"));
        }
        *guard = Some(Job {
            snapshot: Snapshot {
                id: id.clone(),
                cidr: request.cidr,
                total: ips.len(),
                state: "running",
                rows: Vec::new(),
            },
            cancel: cancel.clone(),
        });
    }
    let job_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let mut remaining = ips.into_iter();
        let mut tasks = JoinSet::new();
        let mut failed = false;
        loop {
            while tasks.len() < 8 && !cancel.is_cancelled() {
                let Some(ip) = remaining.next() else {
                    break;
                };
                let token = cancel.clone();
                tasks.spawn(async move {
                    ping::probe(IpAddr::V4(ip), 1000, &token)
                        .await
                        .map(|result| Row {
                            ip: ip.to_string(),
                            result,
                        })
                });
            }
            let Some(result) = tasks.join_next().await else {
                break;
            };
            match result {
                Ok(Some(row)) => {
                    if let Ok(mut guard) = state.0.lock() {
                        if let Some(job) = guard.as_mut().filter(|job| job.snapshot.id == job_id) {
                            job.snapshot.rows.push(row);
                        }
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    failed = true;
                    cancel.cancel();
                }
            }
        }
        if let Ok(mut guard) = state.0.lock() {
            if let Some(job) = guard.as_mut().filter(|job| job.snapshot.id == job_id) {
                job.snapshot.state = if failed {
                    "failed"
                } else if cancel.is_cancelled() {
                    "cancelled"
                } else {
                    "completed"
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
    fn private_bounded_hosts_only() {
        let mut request = Request {
            cidr: "192.168.50.106/24".into(),
            authorized: true,
        };
        let ips = targets(&request).unwrap();
        assert_eq!(ips.len(), 254);
        assert_eq!(ips[0], Ipv4Addr::new(192, 168, 50, 1));
        assert_eq!(ips[253], Ipv4Addr::new(192, 168, 50, 254));
        for cidr in ["8.8.8.0/24", "192.168.50.0/16", "192.168.50.0/31", "::1/24"] {
            request.cidr = cidr.into();
            assert!(targets(&request).is_err());
        }
        request.cidr = "192.168.50.0/24".into();
        request.authorized = false;
        assert!(targets(&request).is_err());
    }
}
