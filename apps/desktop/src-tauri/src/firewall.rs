use netstudio_core::ErrorDto;
use netstudio_platform::firewall::{self, Inventory, Rule};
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
    possible_allows: usize,
    unknown_conditions: usize,
    related_rules: Vec<RelatedRule>,
    related_truncated: bool,
    inventory_partial: bool,
    apply_available: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RelatedRule {
    id: String,
    name: String,
    action: String,
    profile: String,
    protocol: String,
    local_ports: Vec<String>,
    evidence: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Match {
    No,
    Possible,
    Unknown,
}

// Only an explicit contradiction excludes a rule. Dynamic tokens and
// unavailable filters remain unknown; this is not effective policy analysis.
fn profile_match(value: &str, profile: Profile) -> Match {
    let mut unknown = false;
    for part in value.split(',').map(str::trim) {
        if part.eq_ignore_ascii_case("any") || part.eq_ignore_ascii_case(profile.name()) {
            return Match::Possible;
        }
        if !["Domain", "Private", "Public"]
            .iter()
            .any(|p| part.eq_ignore_ascii_case(p))
        {
            unknown = true;
        }
    }
    if unknown {
        Match::Unknown
    } else {
        Match::No
    }
}
fn protocol_match(value: &str, protocol: Protocol) -> Match {
    let value = value.trim();
    if value.eq_ignore_ascii_case("any") || value == "256" {
        return Match::Possible;
    }
    match value.to_ascii_lowercase().as_str() {
        "tcp" | "6" => {
            if matches!(protocol, Protocol::Tcp) {
                Match::Possible
            } else {
                Match::No
            }
        }
        "udp" | "17" => {
            if matches!(protocol, Protocol::Udp) {
                Match::Possible
            } else {
                Match::No
            }
        }
        "icmpv4" | "icmpv6" | "1" | "58" => Match::No,
        _ => Match::Unknown,
    }
}
fn ports_match(values: &[String], port: u16) -> Match {
    let mut unknown = values.is_empty();
    for value in values {
        let value = value.trim();
        if value.eq_ignore_ascii_case("any") {
            return Match::Possible;
        }
        if let Ok(single) = value.parse::<u16>() {
            if single == port {
                return Match::Possible;
            }
        } else if let Some((from, to)) = value.split_once('-') {
            match (from.parse::<u16>(), to.parse::<u16>()) {
                (Ok(a), Ok(b)) if a <= b => {
                    if (a..=b).contains(&port) {
                        return Match::Possible;
                    }
                }
                _ => unknown = true,
            }
        } else {
            unknown = true;
        }
    }
    if unknown {
        Match::Unknown
    } else {
        Match::No
    }
}
fn rule_match(rule: &Rule, request: &Request) -> Match {
    if rule.enabled.eq_ignore_ascii_case("false") || rule.direction.eq_ignore_ascii_case("outbound")
    {
        return Match::No;
    }
    let p = profile_match(&rule.profile, request.profile);
    if p == Match::No {
        return Match::No;
    }
    if !rule.filters_known {
        return Match::Unknown;
    }
    let proto = protocol_match(&rule.protocol, request.protocol);
    let ports = ports_match(&rule.local_ports, request.port);
    if proto == Match::No || ports == Match::No {
        return Match::No;
    }
    if [p, proto, ports].contains(&Match::Unknown)
        || !rule.enabled.eq_ignore_ascii_case("true")
        || !rule.direction.eq_ignore_ascii_case("inbound")
    {
        Match::Unknown
    } else {
        Match::Possible
    }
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
    let mut matches = s
        .profiles
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case(r.profile.name()));
    let profile = matches.next();
    if matches.next().is_some() {
        blockers.push("profile_ambiguous");
    }
    match profile {
        None => blockers.push("profile_unknown"),
        Some(p) => {
            if !p.enabled.eq_ignore_ascii_case("true") {
                blockers.push("profile_disabled_or_unknown");
            }
            if p.allow_local_rules.eq_ignore_ascii_case("false") {
                blockers.push("local_rules_disallowed");
            } else if !p.allow_local_rules.eq_ignore_ascii_case("true") {
                blockers.push("local_rules_unknown");
            }
            if p.allow_inbound_rules.eq_ignore_ascii_case("false") {
                blockers.push("inbound_rules_disallowed");
            } else if !p.allow_inbound_rules.eq_ignore_ascii_case("true") {
                blockers.push("inbound_rules_unknown");
            }
        }
    }
    // Remote/local addresses, application, service, interface, IPsec and
    // policy precedence are deliberately not used to declare reachability.
    let mut possible_blocks = 0;
    let mut possible_allows = 0;
    let mut unknown_conditions = 0;
    let mut related_rules = Vec::new();
    for rule in &s.rules {
        let evidence = rule_match(rule, &r);
        if evidence == Match::No {
            continue;
        }
        let block = rule.action.eq_ignore_ascii_case("block");
        let allow = rule.action.eq_ignore_ascii_case("allow");
        if block {
            possible_blocks += 1;
        }
        if allow {
            possible_allows += 1;
        }
        if evidence == Match::Unknown || (!block && !allow) {
            unknown_conditions += 1;
        }
        related_rules.push(RelatedRule {
            id: rule.id.clone(),
            name: rule.name.clone(),
            action: rule.action.clone(),
            profile: rule.profile.clone(),
            protocol: rule.protocol.clone(),
            local_ports: rule.local_ports.clone(),
            evidence: if evidence == Match::Unknown {
                "unknown"
            } else {
                "possible"
            },
        });
    }
    // Put potentially blocking and uncertain rules before allow rules.
    related_rules.sort_by_key(|rule| {
        (
            !rule.action.eq_ignore_ascii_case("block"),
            rule.evidence != "unknown",
        )
    });
    let related_truncated = related_rules.len() > 100;
    related_rules.truncate(100);
    if possible_blocks > 0 {
        blockers.push("review_block_rules");
    }
    if unknown_conditions > 0 {
        blockers.push("review_unknown_rules");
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
        possible_allows,
        unknown_conditions,
        related_rules,
        related_truncated,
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
    fn matching_excludes_only_known_contradictions() {
        let mut request = Request {
            protocol: Protocol::Tcp,
            port: 9507,
            profile: Profile::Private,
            remote_address: "192.168.50.3".into(),
            description: "fixture".into(),
        };
        let mut rule = Rule {
            id: "fixture".into(),
            name: "fixture".into(),
            enabled: "True".into(),
            direction: "Inbound".into(),
            action: "Block".into(),
            profile: "Private".into(),
            source_type: "Local".into(),
            policy_source: "PersistentStore".into(),
            protocol: "6".into(),
            local_ports: vec!["9500-9510".into()],
            remote_ports: vec![],
            local_addresses: vec![],
            remote_addresses: vec![],
            filters_known: true,
        };
        assert_eq!(rule_match(&rule, &request), Match::Possible);
        request.protocol = Protocol::Udp;
        assert_eq!(rule_match(&rule, &request), Match::No);
        request.protocol = Protocol::Tcp;
        rule.local_ports = vec!["RPC".into()];
        assert_eq!(rule_match(&rule, &request), Match::Unknown);
        rule.filters_known = false;
        assert_eq!(rule_match(&rule, &request), Match::Unknown);
        rule.profile = "Public".into();
        assert_eq!(rule_match(&rule, &request), Match::No);
        rule.profile = "Any".into();
        rule.direction = "Outbound".into();
        assert_eq!(rule_match(&rule, &request), Match::No);
    }
    #[test]
    fn unknown_and_duplicate_profiles_are_blockers() {
        let p = firewall::Profile {
            name: "Private".into(),
            enabled: "True".into(),
            default_inbound: "Block".into(),
            default_outbound: "Allow".into(),
            allow_local_rules: "NotConfigured".into(),
            allow_inbound_rules: "Unknown".into(),
        };
        let inventory = Inventory {
            profiles: vec![p.clone(), p],
            rules: vec![],
            total: 0,
            truncated: false,
            filters_incomplete: false,
        };
        let request = Request {
            protocol: Protocol::Tcp,
            port: 9507,
            profile: Profile::Private,
            remote_address: "192.168.50.3".into(),
            description: "fixture".into(),
        };
        let plan = prepare(&inventory, request).unwrap();
        assert!(plan.blockers.contains(&"profile_ambiguous"));
        assert!(plan.blockers.contains(&"local_rules_unknown"));
        assert!(plan.blockers.contains(&"inbound_rules_unknown"));
        assert!(!plan.apply_available);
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
