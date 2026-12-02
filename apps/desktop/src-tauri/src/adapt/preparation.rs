//! A persisted *proposal*, never an authorization or executable rollback.
use super::{plan, read, AdaptState, PlanRequest};
use crate::AppState;
use netstudio_core::ErrorDto;
use netstudio_platform::adapt::Inventory;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    net::Ipv4Addr,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::State;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    index: u32,
    target: Ipv4Addr,
    prefix: u8,
    candidate: Ipv4Addr,
    confirmed: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preparation {
    id: String,
    created_at: i64,
    index: u32,
    adapter_name: String,
    adapter_guid: String,
    target: Ipv4Addr,
    candidate: Ipv4Addr,
    prefix: u8,
    before: Inventory,
    config_hash: String,
    blockers: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    preparation: Preparation,
    state: &'static str,
    configuration_unchanged: bool,
    apply_available: bool,
    watchdog_available: bool,
}

fn now() -> Result<i64, ErrorDto> {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ErrorDto::validation("Invalid system clock"))?
        .as_secs();
    i64::try_from(n).map_err(|_| ErrorDto::validation("Invalid system clock"))
}

// Compare stable config, not volatile neighbor cache or IPv4 address state.
// State/conflicts are checked independently by re-running the plan.
fn config_hash(s: &Inventory) -> Result<String, ErrorDto> {
    let mut rows = Vec::new();
    for a in &s.adapters {
        let mut dns = a.dns.clone();
        dns.sort();
        rows.push(serde_json::to_string(&(
            "adapter", a.index, &a.guid, &a.name, &a.mac, a.physical, &a.dhcp, dns,
        )));
    }
    for a in &s.addresses {
        rows.push(serde_json::to_string(&(
            "address", a.index, &a.ip, a.prefix,
        )));
    }
    for r in &s.routes {
        rows.push(serde_json::to_string(&(
            "route",
            r.index,
            &r.destination,
            &r.gateway,
            r.metric,
        )));
    }
    let mut rows = rows
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ErrorDto::storage())?;
    rows.sort();
    let raw = serde_json::to_vec(&rows).map_err(|_| ErrorDto::storage())?;
    Ok(format!("{:x}", Sha256::digest(raw)))
}

fn make(snapshot: Inventory, req: Request) -> Result<Preparation, ErrorDto> {
    if !req.confirmed {
        return Err(ErrorDto::validation(
            "Confirm storing the exact proposed configuration",
        ));
    }
    let p = plan(
        &snapshot,
        &PlanRequest {
            index: req.index,
            target: req.target,
            prefix: req.prefix,
        },
    )?;
    let adapter = snapshot
        .adapters
        .iter()
        .find(|a| a.index == req.index && a.physical)
        .ok_or_else(|| ErrorDto::validation("Adapter missing"))?;
    if adapter
        .guid
        .trim_matches(['{', '}'])
        .parse::<uuid::Uuid>()
        .is_err()
    {
        return Err(ErrorDto::validation(
            "Stable Windows adapter GUID unavailable",
        ));
    }
    if !p
        .candidates
        .iter()
        .any(|ip| ip.parse::<Ipv4Addr>().ok() == Some(req.candidate))
    {
        return Err(ErrorDto::validation(
            "Candidate no longer appears in fresh plan",
        ));
    }
    let hash = config_hash(&snapshot)?;
    Ok(Preparation {
        id: uuid::Uuid::new_v4().to_string(),
        created_at: now()?,
        index: req.index,
        adapter_name: adapter.name.clone(),
        adapter_guid: adapter.guid.clone(),
        target: req.target,
        candidate: req.candidate,
        prefix: req.prefix,
        before: snapshot,
        config_hash: hash,
        blockers: p.blockers.iter().map(|s| s.to_string()).collect(),
    })
}

fn review(saved: Preparation, current: &Inventory) -> Result<Review, ErrorDto> {
    let same = !current.truncated && config_hash(current)? == saved.config_hash;
    let valid = plan(
        current,
        &PlanRequest {
            index: saved.index,
            target: saved.target,
            prefix: saved.prefix,
        },
    )
    .ok()
    .is_some_and(|p| {
        p.blockers.is_empty()
            && p.candidates
                .iter()
                .any(|ip| ip.parse::<Ipv4Addr>().ok() == Some(saved.candidate))
    });
    let same_identity = current
        .adapters
        .iter()
        .any(|a| a.index == saved.index && a.guid == saved.adapter_guid);
    let fresh = now()?
        .checked_sub(saved.created_at)
        .is_some_and(|age| (0..=300).contains(&age));
    let state = if !same || !same_identity {
        "configuration_changed"
    } else if !fresh {
        "expired"
    } else if !valid {
        "blocked"
    } else {
        "prepared"
    };
    Ok(Review {
        preparation: saved,
        state,
        configuration_unchanged: same && same_identity,
        apply_available: false,
        watchdog_available: false,
    })
}

#[tauri::command]
pub async fn network_prepare(
    request: Request,
    app: State<'_, AppState>,
    state: State<'_, AdaptState>,
) -> Result<Preparation, ErrorDto> {
    let _permit = state
        .0
        .try_acquire()
        .map_err(|_| ErrorDto::validation("Network inventory busy"))?;
    let p = make(read().await?, request)?;
    let raw = serde_json::to_string(&p).map_err(|_| ErrorDto::storage())?;
    let store = app.store.clone();
    let id = p.id.clone();
    let at = p.created_at;
    tokio::task::spawn_blocking(move || store.network_preparation_put(&id, &raw, at))
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())?;
    Ok(p)
}

#[tauri::command]
pub async fn network_preparation_get(
    app: State<'_, AppState>,
) -> Result<Option<Preparation>, ErrorDto> {
    let store = app.store.clone();
    let raw = tokio::task::spawn_blocking(move || store.network_preparation_get())
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())?;
    raw.map(|s| serde_json::from_str(&s).map_err(|_| ErrorDto::storage()))
        .transpose()
}

#[tauri::command]
pub async fn network_preparation_review(
    app: State<'_, AppState>,
    state: State<'_, AdaptState>,
) -> Result<Review, ErrorDto> {
    let _permit = state
        .0
        .try_acquire()
        .map_err(|_| ErrorDto::validation("Network inventory busy"))?;
    let saved = network_preparation_get(app)
        .await?
        .ok_or_else(|| ErrorDto::validation("No saved preparation"))?;
    review(saved, &read().await?)
}

#[tauri::command]
pub async fn network_preparation_discard(
    id: String,
    app: State<'_, AppState>,
    state: State<'_, AdaptState>,
) -> Result<bool, ErrorDto> {
    let _permit = state
        .0
        .try_acquire()
        .map_err(|_| ErrorDto::validation("Network inventory busy"))?;
    let store = app.store.clone();
    tokio::task::spawn_blocking(move || store.network_preparation_discard(&id))
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())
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
                guid: "{c5405874-64e2-41d5-9b35-81901965ea53}".into(),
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
    fn request() -> Request {
        Request {
            index: 2,
            target: "192.168.50.3".parse().unwrap(),
            candidate: "192.168.50.1".parse().unwrap(),
            prefix: 24,
            confirmed: true,
        }
    }
    #[test]
    fn preparation_never_enables_apply() {
        let s = fixture();
        let p = make(s.clone(), request()).unwrap();
        let r = review(p.clone(), &s).unwrap();
        assert_eq!(r.state, "prepared");
        assert!(!r.apply_available);
        assert!(!r.watchdog_available);
        let mut changed = s;
        changed.adapters[0].dhcp = Some("Enabled".into());
        assert_eq!(review(p, &changed).unwrap().state, "configuration_changed");
    }
    #[test]
    fn expiry_and_candidate_change() {
        let mut s = fixture();
        let mut p = make(s.clone(), request()).unwrap();
        p.created_at -= 301;
        assert_eq!(review(p, &s).unwrap().state, "expired");
        s.addresses.push(Address {
            index: 2,
            ip: "192.168.50.1".into(),
            prefix: 24,
            state: "Preferred".into(),
        });
        assert!(make(s, request()).is_err());
    }
}
