pub mod discovery;
pub mod preparation;

use netstudio_core::ErrorDto;
use netstudio_platform::adapt::{inventory, Inventory};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, net::Ipv4Addr};
use tauri::State;

pub struct AdaptState(tokio::sync::Semaphore);

impl Default for AdaptState {
    fn default() -> Self {
        Self(tokio::sync::Semaphore::new(1))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanRequest {
    index: u32,
    target: Ipv4Addr,
    prefix: u8,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    index: u32,
    adapter_name: String,
    target: String,
    subnet: String,
    mask: String,
    existing: Vec<String>,
    candidates: Vec<String>,
    confidence: &'static str,
    blockers: Vec<&'static str>,
    observed_target: bool,
    already_on_subnet: bool,
    apply_available: bool,
    inspected_candidates: usize,
}

fn range(ip: Ipv4Addr, prefix: u8) -> Option<(u32, u32)> {
    if prefix > 32 {
        return None;
    }
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    let start = u32::from(ip) & mask;
    Some((start, start | !mask))
}

fn parse_range(raw: &str) -> Option<(u32, u32)> {
    let (ip, prefix) = raw.split_once('/')?;
    range(ip.parse().ok()?, prefix.parse().ok()?)
}

fn overlaps(a: (u32, u32), b: (u32, u32)) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}

fn private_subnet(bounds: (u32, u32)) -> bool {
    [("10.0.0.0", 8), ("172.16.0.0", 12), ("192.168.0.0", 16)]
        .iter()
        .any(|(ip, p)| {
            range(ip.parse().expect("static IP"), *p)
                .is_some_and(|r| r.0 <= bounds.0 && r.1 >= bounds.1)
        })
}

fn plan(snapshot: &Inventory, req: &PlanRequest) -> Result<Plan, ErrorDto> {
    let adapter = snapshot
        .adapters
        .iter()
        .find(|a| a.index == req.index && a.physical)
        .ok_or_else(|| ErrorDto::validation("Select an existing physical adapter"))?;
    if !(8..=30).contains(&req.prefix) || !req.target.is_private() {
        return Err(ErrorDto::validation(
            "First slice supports explicit RFC1918 IPv4 target and prefix /8–/30",
        ));
    }
    let bounds =
        range(req.target, req.prefix).ok_or_else(|| ErrorDto::validation("Invalid prefix"))?;
    let target = u32::from(req.target);
    if !private_subnet(bounds) || target == bounds.0 || target == bounds.1 {
        return Err(ErrorDto::validation(
            "Target must be a usable host in an entirely private subnet",
        ));
    }
    let mut blocked = Vec::new();
    if snapshot.truncated {
        blocked.push("inventory_truncated");
    }
    if !adapter.status.eq_ignore_ascii_case("up") {
        blocked.push("link_not_up");
    }
    if adapter.dhcp.as_deref() != Some("Disabled") {
        blocked.push("dhcp_enabled_or_unknown");
    }
    if snapshot
        .routes
        .iter()
        .any(|r| r.index == req.index && matches!(r.destination.as_str(), "0.0.0.0/0" | "::/0"))
    {
        blocked.push("default_route");
    }
    let existing: Vec<String> = snapshot
        .addresses
        .iter()
        .filter(|a| a.index == req.index)
        .map(|a| format!("{}/{}", a.ip, a.prefix))
        .collect();
    let already = snapshot.addresses.iter().any(|a| {
        a.index == req.index
            && a.state.eq_ignore_ascii_case("preferred")
            && a.ip
                .parse::<Ipv4Addr>()
                .ok()
                .and_then(|ip| range(ip, a.prefix))
                .is_some_and(|r| r.0 <= target && target <= r.1)
    });
    if already {
        blocked.push("target_on_existing_subnet");
    }
    if snapshot
        .addresses
        .iter()
        .filter(|a| a.index != req.index)
        .any(|a| {
            a.ip.parse::<Ipv4Addr>()
                .ok()
                .and_then(|ip| range(ip, a.prefix))
                .is_some_and(|r| overlaps(bounds, r))
        })
    {
        blocked.push("overlapping_interface");
    }
    if snapshot
        .routes
        .iter()
        .filter(|r| r.index != req.index && r.destination != "0.0.0.0/0")
        .any(|r| parse_range(&r.destination).is_some_and(|b| overlaps(bounds, b)))
    {
        blocked.push("overlapping_route");
    }
    let mut used: HashSet<Ipv4Addr> = snapshot
        .addresses
        .iter()
        .filter_map(|a| a.ip.parse().ok())
        .collect();
    used.extend(
        snapshot
            .neighbors
            .iter()
            .filter_map(|a| a.ip.parse::<Ipv4Addr>().ok()),
    );
    used.extend(
        snapshot
            .routes
            .iter()
            .filter_map(|a| a.gateway.parse::<Ipv4Addr>().ok()),
    );
    used.extend(
        snapshot
            .adapters
            .iter()
            .flat_map(|a| a.dns.iter())
            .filter_map(|a| a.parse::<Ipv4Addr>().ok()),
    );
    used.insert(req.target);
    let observed_target = snapshot.neighbors.iter().any(|n| {
        n.index == req.index
            && n.ip.parse::<Ipv4Addr>().ok() == Some(req.target)
            && !n.mac.is_empty()
            && !matches!(n.state.as_str(), "Unreachable" | "Incomplete")
    });
    let mut candidates = Vec::new();
    let mut inspected = 0;
    // Examine at most 256 usable addresses in the subnet near the target.
    // These are only unobserved candidates, not proven free addresses.
    if !snapshot.truncated {
        let first = bounds.0 + 1;
        let last = bounds.1 - 1;
        let start = target
            .saturating_sub(128)
            .max(first)
            .min(last.saturating_sub(255).max(first));
        for ip in start..=start.saturating_add(255).min(last) {
            inspected += 1;
            let address = Ipv4Addr::from(ip);
            if !used.contains(&address) {
                candidates.push(address.to_string());
                if candidates.len() >= 8 {
                    break;
                }
            }
        }
    }
    // No apply endpoint exists in this slice. No observation proves vacancy.
    Ok(Plan {
        index: req.index,
        adapter_name: adapter.name.clone(),
        target: req.target.to_string(),
        subnet: format!("{}/{}", Ipv4Addr::from(bounds.0), req.prefix),
        mask: Ipv4Addr::from(u32::MAX << (32 - req.prefix)).to_string(),
        existing,
        candidates,
        confidence: "manual_prefix_unverified",
        blockers: blocked,
        observed_target,
        already_on_subnet: already,
        apply_available: false,
        inspected_candidates: inspected,
    })
}

async fn read() -> Result<Inventory, ErrorDto> {
    inventory().await.map_err(|e| ErrorDto {
        code: e.code(),
        message: "Cannot read Windows network configuration",
        retryable: true,
    })
}

#[tauri::command]
pub async fn adapt_inventory(state: State<'_, AdaptState>) -> Result<Inventory, ErrorDto> {
    let _permit = state
        .0
        .try_acquire()
        .map_err(|_| ErrorDto::validation("Inventory already running"))?;
    read().await
}

#[tauri::command]
pub async fn adapt_plan(
    request: PlanRequest,
    state: State<'_, AdaptState>,
) -> Result<Plan, ErrorDto> {
    let _permit = state
        .0
        .try_acquire()
        .map_err(|_| ErrorDto::validation("Inventory already running"))?;
    plan(&read().await?, &request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use netstudio_platform::adapt::{Adapter, Address, Neighbor, Route};
    fn fixture() -> Inventory {
        Inventory {
            adapters: vec![Adapter {
                index: 2,
                name: "Ethernet".into(),
                guid: "fixture-guid".into(),
                description: "fixture".into(),
                status: "Up".into(),
                mac: "00-11-22-33-44-55".into(),
                physical: true,
                dhcp: Some("Enabled".into()),
                dns: vec!["192.168.50.2".into()],
            }],
            addresses: vec![Address {
                index: 2,
                ip: "192.168.50.3".into(),
                prefix: 24,
                state: "Preferred".into(),
            }],
            neighbors: vec![Neighbor {
                index: 2,
                ip: "192.168.50.4".into(),
                mac: "00-11-22-33-44-66".into(),
                state: "Stale".into(),
            }],
            routes: vec![Route {
                index: 2,
                destination: "0.0.0.0/0".into(),
                gateway: "192.168.50.1".into(),
                metric: 10,
            }],
            truncated: false,
        }
    }
    #[test]
    fn excludes_observed_addresses_and_protects_uplink() {
        let result = plan(
            &fixture(),
            &PlanRequest {
                index: 2,
                target: "192.168.50.5".parse().unwrap(),
                prefix: 24,
            },
        )
        .unwrap();
        assert!(result.blockers.contains(&"dhcp_enabled_or_unknown"));
        assert!(result.blockers.contains(&"default_route"));
        assert!(result.already_on_subnet);
        assert!(!result.apply_available);
        for n in 0..=5 {
            assert!(!result.candidates.contains(&format!("192.168.50.{n}")));
        }
        assert!(!result.candidates.contains(&"192.168.50.255".into()));
    }
    #[test]
    fn refuses_nonprivate_or_network_host_and_incomplete_inventory() {
        for target in ["8.8.8.8", "192.168.50.0", "192.168.50.255"] {
            assert!(plan(
                &fixture(),
                &PlanRequest {
                    index: 2,
                    target: target.parse().unwrap(),
                    prefix: 24
                }
            )
            .is_err());
        }
        let mut s = fixture();
        s.truncated = true;
        let result = plan(
            &s,
            &PlanRequest {
                index: 2,
                target: "192.168.50.5".parse().unwrap(),
                prefix: 24,
            },
        )
        .unwrap();
        assert!(result.candidates.is_empty());
        assert!(result.blockers.contains(&"inventory_truncated"));
    }
    #[test]
    fn detects_other_adapter_route_overlap() {
        let mut s = fixture();
        s.routes.push(Route {
            index: 3,
            destination: "192.168.1.0/24".into(),
            gateway: "0.0.0.0".into(),
            metric: 1,
        });
        let result = plan(
            &s,
            &PlanRequest {
                index: 2,
                target: "192.168.1.10".parse().unwrap(),
                prefix: 24,
            },
        )
        .unwrap();
        assert!(result.blockers.contains(&"overlapping_route"));
    }
}
