use super::{overlaps, parse_range, private_subnet, range, read};
use netstudio_core::ErrorDto;
use netstudio_platform::{
    adapt::{arp_observe, Inventory},
    ping::{self, PingResult},
};
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::State;
use tokio_util::sync::CancellationToken;

const MAX_HOSTS: usize = 254;
const BUDGET: Duration = Duration::from_secs(120);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    index: u32,
    source: Ipv4Addr,
    cidr: String,
    candidate: Option<Ipv4Addr>,
    authorized: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    ip: String,
    mac: Option<String>,
    state: &'static str,
    os_code: Option<u32>,
    ping: Option<PingResult>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    id: String,
    state: &'static str,
    source: String,
    index: u32,
    cidr: String,
    total: usize,
    rows: Vec<Observation>,
    message: Option<&'static str>,
}

struct Job {
    snapshot: Snapshot,
    cancel: CancellationToken,
}
#[derive(Clone, Default)]
pub struct DiscoveryState(Arc<Mutex<Option<Job>>>);

impl DiscoveryState {
    fn update(&self, id: &str, f: impl FnOnce(&mut Snapshot)) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(job) = guard.as_mut().filter(|j| j.snapshot.id == id) {
                f(&mut job.snapshot);
            }
        }
    }
    pub fn stop_on_exit(&self) {
        if let Ok(guard) = self.0.lock() {
            if let Some(job) = guard.as_ref() {
                job.cancel.cancel();
            }
        }
    }
}
fn failure(message: &'static str) -> ErrorDto {
    ErrorDto {
        code: "discovery",
        message,
        retryable: true,
    }
}

fn targets(snapshot: &Inventory, req: &Request) -> Result<Vec<Ipv4Addr>, ErrorDto> {
    if !req.authorized || snapshot.truncated {
        return Err(ErrorDto::validation(
            "Explicit scope approval and complete inventory required",
        ));
    }
    let adapter = snapshot
        .adapters
        .iter()
        .find(|a| a.index == req.index && a.physical && a.status.eq_ignore_ascii_case("up"))
        .ok_or_else(|| ErrorDto::validation("Select an up physical adapter"))?;
    let _ = adapter;
    let bounds =
        parse_range(&req.cidr).ok_or_else(|| ErrorDto::validation("Enter an IPv4 CIDR"))?;
    let (ip, prefix) = req
        .cidr
        .split_once('/')
        .ok_or_else(|| ErrorDto::validation("Enter an IPv4 CIDR"))?;
    let prefix: u8 = prefix
        .parse()
        .map_err(|_| ErrorDto::validation("Invalid prefix"))?;
    if !(24..=30).contains(&prefix)
        || ip.parse::<Ipv4Addr>().ok() != Some(Ipv4Addr::from(bounds.0))
        || !private_subnet(bounds)
    {
        return Err(ErrorDto::validation(
            "Use canonical private IPv4 network /24–/30",
        ));
    }
    let mut matching = snapshot
        .addresses
        .iter()
        .filter(|a| a.ip.parse::<Ipv4Addr>().ok() == Some(req.source));
    let source = matching
        .next()
        .filter(|a| a.index == req.index && a.state.eq_ignore_ascii_case("preferred"))
        .ok_or_else(|| {
            ErrorDto::validation(
                "Source must be a preferred IPv4 address on the selected interface",
            )
        })?;
    if matching.next().is_some() {
        return Err(ErrorDto::validation("Source address is not unique"));
    }
    let source_bounds = range(req.source, source.prefix)
        .ok_or_else(|| ErrorDto::validation("Invalid source prefix"))?;
    if source.prefix > 30
        || !req.source.is_private()
        || source_bounds.0 > bounds.0
        || source_bounds.1 < bounds.1
    {
        return Err(ErrorDto::validation(
            "Scope must fit the selected source's existing on-link subnet",
        ));
    }
    let on_link = snapshot.routes.iter().any(|r| {
        r.index == req.index
            && r.gateway == "0.0.0.0"
            && parse_range(&r.destination).is_some_and(|b| b.0 <= bounds.0 && b.1 >= bounds.1)
    });
    if !on_link {
        return Err(ErrorDto::validation("No matching on-link route"));
    }
    // Conservative: refuse overlapping non-default routes on other interfaces
    // or routed destinations on the selected adapter.
    if snapshot.routes.iter().any(|r| {
        r.destination != "0.0.0.0/0"
            && (r.index != req.index || r.gateway != "0.0.0.0")
            && parse_range(&r.destination).is_some_and(|b| overlaps(bounds, b))
    }) || snapshot.addresses.iter().any(|a| {
        a.index != req.index
            && a.ip
                .parse::<Ipv4Addr>()
                .ok()
                .and_then(|ip| range(ip, a.prefix))
                .is_some_and(|b| overlaps(bounds, b))
    }) {
        return Err(ErrorDto::validation(
            "Ambiguous or overlapping route; discovery refused",
        ));
    }
    if let Some(candidate) = req.candidate {
        let n = u32::from(candidate);
        if n <= bounds.0 || n >= bounds.1 || candidate == req.source {
            return Err(ErrorDto::validation(
                "Candidate is outside usable scope or equals source",
            ));
        }
        return Ok(vec![candidate]);
    }
    let rows: Vec<_> = (bounds.0 + 1..bounds.1)
        .map(Ipv4Addr::from)
        .filter(|ip| *ip != req.source)
        .collect();
    if rows.is_empty() || rows.len() > MAX_HOSTS {
        return Err(ErrorDto::validation("Scope exceeds host limit"));
    }
    Ok(rows)
}

fn observed(snapshot: &Inventory, req: &Request, ip: Ipv4Addr) -> Option<Observation> {
    if snapshot
        .addresses
        .iter()
        .any(|a| a.ip.parse::<Ipv4Addr>().ok() == Some(ip))
    {
        return Some(Observation {
            ip: ip.to_string(),
            mac: None,
            state: "local_address",
            os_code: None,
            ping: None,
        });
    }
    if snapshot
        .routes
        .iter()
        .any(|r| r.gateway.parse::<Ipv4Addr>().ok() == Some(ip))
        || snapshot
            .adapters
            .iter()
            .any(|a| a.dns.iter().any(|s| s.parse::<Ipv4Addr>().ok() == Some(ip)))
    {
        return Some(Observation {
            ip: ip.to_string(),
            mac: None,
            state: "reserved_known",
            os_code: None,
            ping: None,
        });
    }
    snapshot
        .neighbors
        .iter()
        .find(|n| {
            n.index == req.index
                && n.ip.parse::<Ipv4Addr>().ok() == Some(ip)
                && !n.mac.is_empty()
                && !matches!(n.state.as_str(), "Incomplete" | "Unreachable")
        })
        .map(|n| Observation {
            ip: ip.to_string(),
            mac: Some(n.mac.clone()),
            state: "cached_neighbor",
            os_code: None,
            ping: None,
        })
}

#[tauri::command]
pub fn discovery_get(state: State<'_, DiscoveryState>) -> Result<Option<Snapshot>, ErrorDto> {
    let guard = state
        .0
        .lock()
        .map_err(|_| failure("Discovery state unavailable"))?;
    Ok(guard.as_ref().map(|j| j.snapshot.clone()))
}
#[tauri::command]
pub fn discovery_cancel(id: String, state: State<'_, DiscoveryState>) -> Result<(), ErrorDto> {
    let mut guard = state
        .0
        .lock()
        .map_err(|_| failure("Discovery state unavailable"))?;
    if let Some(job) = guard
        .as_mut()
        .filter(|j| j.snapshot.id == id && j.snapshot.state == "running")
    {
        job.snapshot.state = "cancelling";
        job.cancel.cancel();
    }
    Ok(())
}
#[tauri::command]
pub async fn discovery_start(
    request: Request,
    state: State<'_, DiscoveryState>,
) -> Result<String, ErrorDto> {
    let snapshot = read().await?;
    let ips = targets(&snapshot, &request)?;
    let state = state.inner().clone();
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    {
        let mut guard = state
            .0
            .lock()
            .map_err(|_| failure("Discovery state unavailable"))?;
        if guard
            .as_ref()
            .is_some_and(|j| matches!(j.snapshot.state, "running" | "cancelling"))
        {
            return Err(failure("Discovery already running"));
        }
        *guard = Some(Job {
            snapshot: Snapshot {
                id: id.clone(),
                state: "running",
                source: request.source.to_string(),
                index: request.index,
                cidr: request.cidr.clone(),
                total: ips.len(),
                rows: Vec::new(),
                message: None,
            },
            cancel: cancel.clone(),
        });
    }
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let start = Instant::now();
        let mut terminal = "completed";
        for ip in ips {
            if cancel.is_cancelled() {
                terminal = "cancelled";
                break;
            }
            if start.elapsed() >= BUDGET {
                terminal = "limited";
                break;
            }
            // Re-read at batch boundaries in a future revision; this snapshot
            // is only preflight evidence, not an OS routing lock.
            let cached = observed(&snapshot, &request, ip);
            let mut row = if cached.as_ref().is_some_and(|r| {
                matches!(
                    r.state,
                    "local_address" | "reserved_known" | "cached_neighbor"
                )
            }) {
                cached.expect("checked")
            } else {
                let source = request.source;
                // Native SendARP is synchronous and not cancellable mid-call.
                // Wait for it to finish, never leave detached probes running.
                match tokio::task::spawn_blocking(move || arp_observe(source, ip)).await {
                    Ok(result) => Observation {
                        ip: ip.to_string(),
                        state: if result.mac.is_some() {
                            "mac_observed"
                        } else {
                            "not_confirmed"
                        },
                        mac: result.mac,
                        os_code: Some(result.code),
                        ping: None,
                    },
                    Err(_) => {
                        terminal = "failed";
                        break;
                    }
                }
            };
            // Only unresolved ARP targets need additional ICMP evidence. A reply
            // indicates reachability, not necessarily the same L2 device. The
            // existing ping adapter uses OS routing (not a source-bound socket).
            if row.state == "not_confirmed"
                && !cancel.is_cancelled()
                && start.elapsed() < BUDGET
            {
                row.ping = ping::probe(IpAddr::V4(ip), 1000, &cancel).await;
                if row
                    .ping
                    .as_ref()
                    .is_some_and(|p| p.status == ping::PingStatus::Reply)
                {
                    row.state = "ping_reply";
                }
            }
            state.update(&task_id, |s| s.rows.push(row));
            tokio::select! {_=cancel.cancelled()=>{terminal="cancelled";break;},_=tokio::time::sleep(Duration::from_millis(250))=>{}}
        }
        state.update(&task_id, |s| {
            s.state = terminal;
            s.message = match terminal {
                "limited" => Some("Time budget reached; results are partial"),
                "failed" => Some("Native discovery worker failed"),
                _ => None,
            };
        });
    });
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use netstudio_platform::adapt::{Adapter, Address, Route};
    fn fixture() -> Inventory {
        Inventory {
            adapters: vec![Adapter {
                index: 2,
                name: "Ethernet".into(),
                guid: "fixture-guid".into(),
                description: "fixture".into(),
                status: "Up".into(),
                mac: "".into(),
                physical: true,
                dhcp: Some("Disabled".into()),
                dns: vec![],
            }],
            addresses: vec![Address {
                index: 2,
                ip: "192.168.1.2".into(),
                prefix: 24,
                state: "Preferred".into(),
            }],
            neighbors: vec![],
            routes: vec![Route {
                index: 2,
                destination: "192.168.1.0/24".into(),
                gateway: "0.0.0.0".into(),
                metric: 10,
            }],
            truncated: false,
        }
    }
    fn request() -> Request {
        Request {
            index: 2,
            source: "192.168.1.2".parse().unwrap(),
            cidr: "192.168.1.0/24".into(),
            candidate: None,
            authorized: true,
        }
    }
    #[test]
    fn scope_is_on_link_and_bounded() {
        let s = fixture();
        let mut r = request();
        assert_eq!(targets(&s, &r).unwrap().len(), 253);
        r.cidr = "192.168.2.0/24".into();
        assert!(targets(&s, &r).is_err());
        r.cidr = "192.168.1.0/23".into();
        assert!(targets(&s, &r).is_err());
        r.cidr = "192.168.1.0/24".into();
        r.authorized = false;
        assert!(targets(&s, &r).is_err());
    }
    #[test]
    fn ambiguous_routes_and_invalid_candidate_refused() {
        let mut s = fixture();
        let mut r = request();
        r.candidate = Some("192.168.1.3".parse().unwrap());
        assert_eq!(targets(&s, &r).unwrap().len(), 1);
        s.routes.push(Route {
            index: 3,
            destination: "192.168.1.0/25".into(),
            gateway: "0.0.0.0".into(),
            metric: 1,
        });
        assert!(targets(&s, &r).is_err());
        s.routes.pop();
        r.candidate = Some("192.168.1.255".parse().unwrap());
        assert!(targets(&s, &r).is_err());
    }
}
