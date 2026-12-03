//! Conservative inventory comparison during and after a temporary IPv4 lease.
//! Inventory evidence is not proof of actual source routing, native identity
//! or restoration of all OS state. No probes or mutations here.
use super::{trial, Inventory};
use std::net::{IpAddr, Ipv4Addr};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Review {
    pub baseline: Status,
    pub expected_alias: Status,
    pub on_link_route: Status,
}

fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort();
    v
}
type AdapterKey = (
    u32,
    String,
    String,
    String,
    String,
    bool,
    Option<String>,
    Vec<String>,
);
fn adapter_rows(s: &Inventory) -> Vec<AdapterKey> {
    sorted(
        s.adapters
            .iter()
            .map(|a| {
                (
                    a.index,
                    a.guid.to_ascii_lowercase(),
                    a.name.clone(),
                    a.mac.clone(),
                    a.status.to_ascii_lowercase(),
                    a.physical,
                    a.dhcp.clone(),
                    sorted(a.dns.clone()),
                )
            })
            .collect(),
    )
}
fn addresses(s: &Inventory) -> Option<Vec<(u32, IpAddr, u8, String)>> {
    Some(sorted(
        s.addresses
            .iter()
            .map(|a| {
                let ip: IpAddr = a.ip.parse().ok()?;
                if a.prefix > if ip.is_ipv4() { 32 } else { 128 } {
                    return None;
                }
                Some((a.index, ip, a.prefix, a.state.to_ascii_lowercase()))
            })
            .collect::<Option<Vec<_>>>()?,
    ))
}
type RouteKey = (u32, IpAddr, u8, IpAddr, u32);
fn routes(s: &Inventory) -> Option<Vec<RouteKey>> {
    Some(sorted(
        s.routes
            .iter()
            .map(|r| {
                let (ip, prefix) = r.destination.split_once('/')?;
                let ip: IpAddr = ip.parse().ok()?;
                let prefix: u8 = prefix.parse().ok()?;
                let gateway: IpAddr = r.gateway.parse().ok()?;
                if ip.is_ipv4() != gateway.is_ipv4() || prefix > if ip.is_ipv4() { 32 } else { 128 }
                {
                    return None;
                }
                Some((r.index, ip, prefix, gateway, r.metric))
            })
            .collect::<Option<Vec<_>>>()?,
    ))
}
fn status(ok: bool) -> Status {
    if ok {
        Status::Pass
    } else {
        Status::Fail
    }
}
fn unknown() -> Review {
    Review {
        baseline: Status::Unknown,
        expected_alias: Status::Unknown,
        on_link_route: Status::Unknown,
    }
}

/// Only allow expected IPv4 alias and on-link subnet/local-host/broadcast
/// route additions on the selected adapter. All original rows (including
/// metrics, DHCP, DNS and address state) must still match exactly.
pub fn during(
    before: &Inventory,
    current: &Inventory,
    guid: Uuid,
    candidate: Ipv4Addr,
    target: Ipv4Addr,
    prefix: u8,
) -> Review {
    if before.truncated || current.truncated {
        return unknown();
    }
    let pre = trial::check(before, guid, candidate, target, prefix);
    let Some(index) = pre.index.filter(|_| pre.blockers.is_empty()) else {
        return unknown();
    };
    let (Some(old_addresses), Some(mut new_addresses), Some(old_routes), Some(mut new_routes)) = (
        addresses(before),
        addresses(current),
        routes(before),
        routes(current),
    ) else {
        return unknown();
    };
    let ip = IpAddr::V4(candidate);
    let aliases: Vec<_> = new_addresses.iter().filter(|a| a.1 == ip).collect();
    let alias_ok = aliases.len() == 1
        && aliases[0].0 == index
        && aliases[0].2 == prefix
        && matches!(aliases[0].3.as_str(), "preferred" | "tentative");
    if alias_ok {
        new_addresses.retain(|a| a.1 != ip);
    }
    let mask = u32::MAX << (32 - prefix);
    let network = Ipv4Addr::from(u32::from(candidate) & mask);
    let broadcast = Ipv4Addr::from(u32::from(network) | !mask);
    // Multiset subtraction: never remove an original route merely because
    // it looks like a newly created route. Extra duplicate routes refuse.
    for r in &old_routes {
        let Some(pos) = new_routes.iter().position(|v| v == r) else {
            return Review {
                baseline: Status::Fail,
                expected_alias: status(alias_ok),
                on_link_route: Status::Unknown,
            };
        };
        new_routes.remove(pos);
    }
    let mut subnet_count = 0;
    let mut host_count = 0;
    let mut broadcast_count = 0;
    let mut unexpected = false;
    for (idx, destination, p, gateway, _) in new_routes {
        if idx != index || gateway != IpAddr::V4(Ipv4Addr::UNSPECIFIED) {
            unexpected = true;
            continue;
        }
        if destination == IpAddr::V4(network) && p == prefix {
            subnet_count += 1;
        } else if destination == ip && p == 32 {
            host_count += 1;
        } else if destination == IpAddr::V4(broadcast) && p == 32 {
            broadcast_count += 1;
        } else {
            unexpected = true;
        }
    }
    let baseline_ok = alias_ok
        && old_addresses == new_addresses
        && adapter_rows(before) == adapter_rows(current)
        && !unexpected
        && subnet_count <= 1
        && host_count <= 1
        && broadcast_count <= 1;
    Review {
        baseline: status(baseline_ok),
        expected_alias: status(alias_ok),
        on_link_route: status(baseline_ok && subnet_count == 1),
    }
}

/// Read-only evidence after expiry/rollback. Never deletes a matching IP
/// based on a stale snapshot, and never repairs unrelated configuration.
pub fn after(before: &Inventory, current: &Inventory, candidate: Ipv4Addr) -> Status {
    if before.truncated || current.truncated {
        return Status::Unknown;
    }
    let (Some(a), Some(b), Some(r), Some(s)) = (
        addresses(before),
        addresses(current),
        routes(before),
        routes(current),
    ) else {
        return Status::Unknown;
    };
    status(
        !b.iter().any(|row| row.1 == IpAddr::V4(candidate))
            && a == b
            && r == s
            && adapter_rows(before) == adapter_rows(current),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapt::{Adapter, Address, Route};
    fn fixture() -> Inventory {
        Inventory {
            adapters: vec![Adapter {
                index: 2,
                name: "Ethernet".into(),
                guid: "00112233-4455-6677-8899-aabbccddeeff".into(),
                description: "fixture".into(),
                status: "Up".into(),
                mac: "00-11-22-33-44-55".into(),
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
            routes: vec![Route {
                index: 2,
                destination: "192.168.1.0/24".into(),
                gateway: "0.0.0.0".into(),
                metric: 10,
            }],
            neighbors: vec![],
            truncated: false,
        }
    }
    fn candidate() -> Ipv4Addr {
        "192.168.50.10".parse().unwrap()
    }
    fn current() -> Inventory {
        let mut s = fixture();
        s.addresses.push(Address {
            index: 2,
            ip: candidate().to_string(),
            prefix: 24,
            state: "Preferred".into(),
        });
        for d in ["192.168.50.0/24", "192.168.50.10/32", "192.168.50.255/32"] {
            s.routes.push(Route {
                index: 2,
                destination: d.into(),
                gateway: "0.0.0.0".into(),
                metric: 256,
            });
        }
        s
    }
    fn review(s: &Inventory) -> Review {
        during(
            &fixture(),
            s,
            Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap(),
            candidate(),
            "192.168.50.3".parse().unwrap(),
            24,
        )
    }
    #[test]
    fn allows_only_expected_delta() {
        assert_eq!(
            review(&current()),
            Review {
                baseline: Status::Pass,
                expected_alias: Status::Pass,
                on_link_route: Status::Pass
            }
        );
        let mut s = current();
        s.routes[0].metric += 1;
        assert_eq!(review(&s).baseline, Status::Fail);
        let mut s = current();
        s.adapters[0].dns.push("192.168.1.1".into());
        assert_eq!(review(&s).baseline, Status::Fail);
    }
    #[test]
    fn unexpected_route_duplicate_or_wrong_adapter_fails() {
        let mut s = current();
        s.routes.push(s.routes[1].clone());
        assert_eq!(review(&s).baseline, Status::Fail);
        let mut s = current();
        s.addresses[1].index = 9;
        assert_eq!(review(&s).expected_alias, Status::Fail);
        let mut s = current();
        s.routes.remove(1);
        assert_eq!(review(&s).on_link_route, Status::Fail);
    }
    #[test]
    fn recovery_is_evidence_not_automatic_cleanup() {
        assert_eq!(after(&fixture(), &fixture(), candidate()), Status::Pass);
        assert_eq!(after(&fixture(), &current(), candidate()), Status::Fail);
        let mut s = fixture();
        s.truncated = true;
        assert_eq!(after(&fixture(), &s, candidate()), Status::Unknown);
    }
}
