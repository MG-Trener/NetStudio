//! Shared conservative read-only trial policy. It does not prove vacancy,
//! authorize network changes or make a snapshot atomic with native mutation.
use super::Inventory;
use std::net::{IpAddr, Ipv4Addr};
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub struct Check {
    pub index: Option<u32>,
    pub blockers: Vec<&'static str>,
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
fn overlaps(a: (u32, u32), b: (u32, u32)) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}
fn guid(raw: &str) -> Option<Uuid> {
    raw.trim_matches(['{', '}'])
        .parse::<Uuid>()
        .ok()
        .filter(|g| !g.is_nil())
}
fn parse_route(raw: &str) -> Option<(IpAddr, u8)> {
    let (ip, prefix) = raw.split_once('/')?;
    let ip: IpAddr = ip.parse().ok()?;
    let prefix: u8 = prefix.parse().ok()?;
    if prefix > if ip.is_ipv4() { 32 } else { 128 } {
        return None;
    }
    Some((ip, prefix))
}

pub fn check(
    snapshot: &Inventory,
    adapter_guid: Uuid,
    candidate: Ipv4Addr,
    target: Ipv4Addr,
    prefix: u8,
) -> Check {
    let mut result = Check {
        index: None,
        blockers: Vec::new(),
    };
    let add = |result: &mut Check, code| {
        if !result.blockers.contains(&code) {
            result.blockers.push(code);
        }
    };
    let Some(bounds) = range(candidate, prefix) else {
        add(&mut result, "trial_scope");
        return result;
    };
    if !(24..=30).contains(&prefix)
        || !candidate.is_private()
        || !target.is_private()
        || candidate == target
        || [candidate, target].iter().any(|ip| {
            let n = u32::from(*ip);
            n <= bounds.0 || n >= bounds.1
        })
    {
        add(&mut result, "trial_scope");
        return result;
    }
    if snapshot.truncated {
        add(&mut result, "trial_inventory");
    }
    let mut matches = snapshot
        .adapters
        .iter()
        .filter(|a| guid(&a.guid) == Some(adapter_guid));
    let selected = matches.next();
    let Some(adapter) = selected.filter(|a| a.physical && !adapter_guid.is_nil()) else {
        add(&mut result, "trial_identity");
        return result;
    };
    if matches.next().is_some()
        || adapter.index == 0
        || snapshot
            .adapters
            .iter()
            .filter(|a| a.index == adapter.index)
            .count()
            != 1
    {
        add(&mut result, "trial_identity");
        return result;
    }
    result.index = Some(adapter.index);
    if !adapter.status.eq_ignore_ascii_case("up") {
        add(&mut result, "trial_link");
    }
    if !adapter
        .dhcp
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case("disabled"))
    {
        add(&mut result, "trial_dhcp");
    }
    for a in &snapshot.addresses {
        match a.ip.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) if a.prefix <= 32 => {
                if ip == candidate {
                    add(&mut result, "trial_candidate_used");
                }
                if ip == target {
                    add(&mut result, "trial_target_local");
                }
                if range(ip, a.prefix).is_some_and(|r| overlaps(bounds, r)) {
                    add(&mut result, "trial_overlap");
                }
            }
            Ok(IpAddr::V6(_)) if a.prefix <= 128 => {}
            _ => add(&mut result, "trial_inventory"),
        }
    }
    for r in &snapshot.routes {
        let Some((ip, p)) = parse_route(&r.destination) else {
            add(&mut result, "trial_inventory");
            continue;
        };
        let Ok(gateway) = r.gateway.parse::<IpAddr>() else {
            add(&mut result, "trial_inventory");
            continue;
        };
        if gateway.is_ipv4() != ip.is_ipv4() {
            add(&mut result, "trial_inventory");
        }
        if gateway == IpAddr::V4(candidate) {
            add(&mut result, "trial_candidate_used");
        }
        if p == 0 {
            if r.index == adapter.index {
                add(&mut result, "trial_uplink");
            }
            continue;
        }
        if let IpAddr::V4(ip) = ip {
            if range(ip, p).is_some_and(|r| overlaps(bounds, r)) {
                // Includes non-default routes on the selected interface.
                add(&mut result, "trial_overlap");
            }
        }
    }
    for n in &snapshot.neighbors {
        match n.ip.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) if ip == candidate => add(&mut result, "trial_candidate_used"),
            Ok(_) => {}
            Err(_) => add(&mut result, "trial_inventory"),
        }
    }
    for d in snapshot.adapters.iter().flat_map(|a| &a.dns) {
        match d.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) if ip == candidate => add(&mut result, "trial_candidate_used"),
            Ok(_) => {}
            Err(_) => add(&mut result, "trial_inventory"),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapt::{Adapter, Address, Neighbor, Route};
    fn fixture() -> Inventory {
        Inventory {
            adapters: vec![Adapter {
                index: 2,
                name: "Ethernet".into(),
                guid: "{00112233-4455-6677-8899-aabbccddeeff}".into(),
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
    fn verify(s: &Inventory) -> Check {
        check(
            s,
            Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap(),
            "192.168.50.10".parse().unwrap(),
            "192.168.50.3".parse().unwrap(),
            24,
        )
    }
    #[test]
    fn clean_is_only_preflight_evidence() {
        let c = verify(&fixture());
        assert_eq!(c.index, Some(2));
        assert!(c.blockers.is_empty());
    }
    #[test]
    fn blocks_same_interface_routed_overlap_and_ipv6_uplink() {
        let mut s = fixture();
        s.routes.push(Route {
            index: 2,
            destination: "192.168.50.0/24".into(),
            gateway: "192.168.1.1".into(),
            metric: 10,
        });
        s.routes.push(Route {
            index: 2,
            destination: "::/0".into(),
            gateway: "fe80::1".into(),
            metric: 10,
        });
        let c = verify(&s);
        assert!(c.blockers.contains(&"trial_overlap"));
        assert!(c.blockers.contains(&"trial_uplink"));
    }
    #[test]
    fn rejects_duplicate_identity_dhcp_and_incomplete_data() {
        let mut s = fixture();
        s.adapters.push(s.adapters[0].clone());
        assert!(verify(&s).blockers.contains(&"trial_identity"));
        s.adapters.pop();
        s.truncated = true;
        s.adapters[0].dhcp = None;
        let c = verify(&s);
        assert!(c.blockers.contains(&"trial_dhcp"));
        assert!(c.blockers.contains(&"trial_inventory"));
    }
    #[test]
    fn rejects_observed_candidate_even_in_incomplete_neighbor_state() {
        let mut s = fixture();
        s.neighbors.push(Neighbor {
            index: 2,
            ip: "192.168.50.10".into(),
            mac: "".into(),
            state: "Incomplete".into(),
        });
        s.addresses.push(Address {
            index: 9,
            ip: "192.168.50.3".into(),
            prefix: 32,
            state: "Tentative".into(),
        });
        let c = verify(&s);
        assert!(c.blockers.contains(&"trial_candidate_used"));
        assert!(c.blockers.contains(&"trial_target_local"));
    }
}
