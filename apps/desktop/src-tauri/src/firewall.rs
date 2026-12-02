use netstudio_core::ErrorDto;
use netstudio_platform::firewall::{self, Inventory};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use tauri::State;

pub struct FirewallState(tokio::sync::Semaphore);
impl Default for FirewallState {
    fn default() -> Self {
        Self(tokio::sync::Semaphore::new(1))
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Protocol {
    Tcp,
    Udp,
}
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Profile {
    Domain,
    Private,
    Public,
}
impl Profile {
    fn name(self) -> &'static str {
        match self {
            Self::Domain => "Domain",
            Self::Private => "Private",
            Self::Public => "Public",
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    protocol: Protocol,
    port: u16,
    profile: Profile,
    remote_address: String,
    description: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    id: String,
    protocol: Protocol,
    port: u16,
    profile: Profile,
    remote_address: String,
    description: String,
    direction: &'static str,
    action: &'static str,
    blockers: Vec<&'static str>,
    possible_blocks: usize,
    inventory_partial: bool,
    apply_available: bool,
}

fn scope(raw: &str) -> Result<String, ErrorDto> {
    if raw == "LocalSubnet" {
        return Ok(raw.into());
    }
    let (ip, prefix) = match raw.split_once('/') {
        Some((ip, p)) => (
            ip,
            p.parse::<u8>()
                .map_err(|_| ErrorDto::validation("Invalid source prefix"))?,
        ),
        None => (raw, 32),
    };
    let ip: Ipv4Addr = ip.parse().map_err(|_| {
        ErrorDto::validation("Use LocalSubnet or an explicit private IPv4 address/CIDR")
    })?;
    if !ip.is_private() || !(24..=32).contains(&prefix) {
        return Err(ErrorDto::validation("Source must be private IPv4 /24–/32"));
    }
    let mask = u32::MAX << (32 - prefix);
    if prefix != 32 && u32::from(ip) & !mask != 0 {
        return Err(ErrorDto::validation("Use canonical network address"));
    }
    Ok(if prefix == 32 {
        ip.to_string()
    } else {
        format!("{ip}/{prefix}")
    })
}
fn prepare(s: &Inventory, r: Request) -> Result<Plan, ErrorDto> {
    if r.port == 0
        || r.description.trim().is_empty()
        || r.description.len() > 128
        || r.description.chars().any(char::is_control)
    {
        return Err(ErrorDto::validation(
            "Port 1–65535 and description up to 128 UTF-8 bytes required",
        ));
    }
    let remote_address = scope(&r.remote_address)?;
    let mut blockers = Vec::new();
    if s.truncated || s.filters_incomplete {
        blockers.push("inventory_partial");
    }
    let profile = s
        .profiles
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(r.profile.name()));
    match profile {
        None => blockers.push("profile_unknown"),
        Some(p) => {
            if !p.enabled.eq_ignore_ascii_case("true") {
                blockers.push("profile_disabled_or_unknown");
            }
            if p.allow_local_rules.eq_ignore_ascii_case("false") {
                blockers.push("local_rules_disallowed");
            }
            if p.allow_inbound_rules.eq_ignore_ascii_case("false") {
                blockers.push("inbound_rules_disallowed");
            }
        }
    }
    // Conservative count, not an effective-policy engine. Address, application,
    // service, interface, IPsec and GPO conditions can affect precedence.
    let possible_blocks = s
        .rules
        .iter()
        .filter(|v| {
            v.enabled.eq_ignore_ascii_case("true")
                && v.direction.eq_ignore_ascii_case("inbound")
                && v.action.eq_ignore_ascii_case("block")
        })
        .count();
    if possible_blocks > 0 {
        blockers.push("review_block_rules");
    }
    Ok(Plan {
        id: format!("NetStudio-{}", uuid::Uuid::new_v4()),
        protocol: r.protocol,
        port: r.port,
        profile: r.profile,
        remote_address,
        description: r.description.trim().to_owned(),
        direction: "inbound",
        action: "allow",
        blockers,
        possible_blocks,
        inventory_partial: s.truncated || s.filters_incomplete,
        apply_available: false,
    })
}
async fn read() -> Result<Inventory, ErrorDto> {
    firewall::inventory().await.map_err(|e|ErrorDto{code:e.code(),message:"Cannot read active Windows Firewall policy; permissions or provider may be unavailable",retryable:true})
}
#[tauri::command]
pub async fn firewall_inventory(state: State<'_, FirewallState>) -> Result<Inventory, ErrorDto> {
    let _permit = state
        .0
        .try_acquire()
        .map_err(|_| ErrorDto::validation("Firewall read already running"))?;
    read().await
}
#[tauri::command]
pub async fn firewall_plan(
    request: Request,
    state: State<'_, FirewallState>,
) -> Result<Plan, ErrorDto> {
    let _permit = state
        .0
        .try_acquire()
        .map_err(|_| ErrorDto::validation("Firewall read already running"))?;
    prepare(&read().await?, request)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narrow_sources_only() {
        for raw in [
            "Any",
            "0.0.0.0/0",
            "8.8.8.8",
            "192.168.1.1/24",
            "192.168.0.0/16",
            "::/0",
            "LocalSubnet;abc",
        ] {
            assert!(scope(raw).is_err());
        }
        assert_eq!(scope("192.168.50.0/24").unwrap(), "192.168.50.0/24");
        assert_eq!(scope("LocalSubnet").unwrap(), "LocalSubnet");
    }
    #[test]
    fn no_apply_even_for_valid_plan() {
        let s = Inventory {
            profiles: vec![],
            rules: vec![],
            total: 0,
            truncated: false,
            filters_incomplete: false,
        };
        let r = Request {
            protocol: Protocol::Tcp,
            port: 9507,
            profile: Profile::Private,
            remote_address: "192.168.50.3".into(),
            description: "fixture".into(),
        };
        let p = prepare(&s, r).unwrap();
        assert!(!p.apply_available);
        assert!(p.blockers.contains(&"profile_unknown"));
    }
}
