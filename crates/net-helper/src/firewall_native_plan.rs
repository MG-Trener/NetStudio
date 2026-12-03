//! Windows NetSecurity operation preview, deliberately no process runner.
//! A Candidate is not an ownership receipt or exhaustive readback. The
//! command text always uses WhatIf; never strip this flag to enable writes.
use crate::firewall_policy::{
    desired_state, Operation, Profile, Protocol, RuleSpec, RuleState, Source,
};
use crate::firewall_transaction::Record;
use netstudio_platform::firewall::Candidate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Policy,
    Pending,
    CandidateMismatch,
    NoChange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    script: &'static str,
    environment: Vec<(&'static str, String)>,
}
impl Preview {
    /// Intended for review and future isolated WhatIf verification only.
    pub fn script(&self) -> &'static str {
        self.script
    }
    pub fn environment(&self) -> &[(&'static str, String)] {
        &self.environment
    }
}

fn name(spec: &RuleSpec) -> String {
    format!("NetStudio-{}", spec.id)
}
fn profile(spec: &RuleSpec) -> &'static str {
    match spec.profile {
        Profile::Domain => "Domain",
        Profile::Private => "Private",
        Profile::Public => "Public",
    }
}
fn protocol(spec: &RuleSpec) -> &'static str {
    match spec.protocol {
        Protocol::Tcp => "TCP",
        Protocol::Udp => "UDP",
    }
}
fn address(spec: &RuleSpec) -> String {
    match &spec.source {
        Source::LocalSubnet => "LocalSubnet".into(),
        Source::PrivateNetwork(ip, 32) => ip.to_string(),
        Source::PrivateNetwork(ip, prefix) => format!("{ip}/{prefix}"),
    }
}
fn eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}
fn one(values: &[String], expected: &str) -> bool {
    values.len() == 1 && eq(&values[0], expected)
}

/// Deliberately strict known-field comparison. Unknown or different values
/// refuse the preview; no guesses for absent properties. Real Windows may
/// normalize addresses/defaults differently, requiring VM evidence. This
/// does not attest rule ownership or unobserved Windows conditions.
pub fn candidate_matches(candidate: &Candidate, state: &RuleState) -> bool {
    let spec = &state.spec;
    if !spec.validate() {
        return false;
    }
    let id = name(spec);
    let proto_number = match spec.protocol {
        Protocol::Tcp => "6",
        Protocol::Udp => "17",
    };
    let source = address(spec);
    let source_matches = one(&candidate.remote_addresses, &source)
        || matches!(&spec.source, Source::PrivateNetwork(ip, 32)
            if one(&candidate.remote_addresses, &format!("{ip}/32")));
    eq(&candidate.id, &id)
        && eq(&candidate.name, &id)
        && candidate.description == spec.description
        && eq(
            &candidate.enabled,
            if state.enabled { "True" } else { "False" },
        )
        && eq(&candidate.direction, "Inbound")
        && eq(&candidate.action, "Allow")
        && eq(&candidate.profile, profile(spec))
        && (eq(&candidate.protocol, protocol(spec)) || candidate.protocol == proto_number)
        && one(&candidate.local_ports, &spec.port.to_string())
        && source_matches
        && one(&candidate.local_addresses, "Any")
        && one(&candidate.remote_ports, "Any")
        && eq(&candidate.edge_traversal, "Block")
        && eq(&candidate.loose_source_mapping, "False")
        && eq(&candidate.local_only_mapping, "False")
        && eq(&candidate.program, "Any")
        && eq(&candidate.package, "Any")
        && eq(&candidate.service, "Any")
        && one(&candidate.interface_aliases, "Any")
        && one(&candidate.interface_types, "Any")
        && eq(&candidate.authentication, "NotRequired")
        && eq(&candidate.encryption, "NotRequired")
        && eq(&candidate.override_block_rules, "False")
        && eq(&candidate.local_user, "Any")
        && eq(&candidate.remote_user, "Any")
        && eq(&candidate.remote_machine, "Any")
        && one(&candidate.icmp_types, "Any")
        && eq(&candidate.dynamic_target, "Any")
}

// No caller-supplied script. All data stays in typed, validated environment
// values, never interpolated into PowerShell source. WhatIf is unconditional.
// The read step inside the scripts checks absence/uniqueness only, not atomic
// compare-and-apply; outside administrators may race. There is no runner.
const CREATE: &str = r#"
$ErrorActionPreference='Stop'
$id=$env:NS_FW_ID
$found=@(NetSecurity\Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object {$_.Name -eq $id} | Select-Object -First 2)
if($found.Count -ne 0){throw 'Rule already exists'}
NetSecurity\New-NetFirewallRule -PolicyStore PersistentStore -Name $id -DisplayName $id -Description $env:NS_FW_DESCRIPTION -Direction Inbound -Action Allow -Enabled True -Profile $env:NS_FW_PROFILE -Protocol $env:NS_FW_PROTOCOL -LocalPort $env:NS_FW_PORT -RemoteAddress $env:NS_FW_SOURCE -LocalAddress Any -RemotePort Any -EdgeTraversalPolicy Block -WhatIf
"#;
const ENABLE: &str = r#"
$ErrorActionPreference='Stop'
$id=$env:NS_FW_ID
$found=@(NetSecurity\Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object {$_.Name -eq $id} | Select-Object -First 2)
if($found.Count -ne 1){throw 'Missing or ambiguous rule'}
NetSecurity\Set-NetFirewallRule -InputObject $found[0] -Enabled True -WhatIf
"#;
const DISABLE: &str = r#"
$ErrorActionPreference='Stop'
$id=$env:NS_FW_ID
$found=@(NetSecurity\Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object {$_.Name -eq $id} | Select-Object -First 2)
if($found.Count -ne 1){throw 'Missing or ambiguous rule'}
NetSecurity\Set-NetFirewallRule -InputObject $found[0] -Enabled False -WhatIf
"#;
const DELETE: &str = r#"
$ErrorActionPreference='Stop'
$id=$env:NS_FW_ID
$found=@(NetSecurity\Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object {$_.Name -eq $id} | Select-Object -First 2)
if($found.Count -ne 1){throw 'Missing or ambiguous rule'}
NetSecurity\Remove-NetFirewallRule -InputObject $found[0] -WhatIf
"#;

/// Review-only mapping. Caller must obtain the record from a protected
/// journal and candidate from successful exact-name inspection. None must
/// mean verified absence, never a failed read. No ownership is created here.
/// A mismatch or pending record refuses even preview. Actual mutation
/// needs a separate trusted adapter and full native acceptance.
pub fn prepare_preview(
    spec: &RuleSpec,
    operation: Operation,
    record: Option<&Record>,
    candidate: Option<&Candidate>,
) -> Result<Preview, Refusal> {
    let owned = match record {
        Some(Record::Pending { .. }) => return Err(Refusal::Pending),
        Some(Record::Owned(state)) => Some(state),
        None => None,
    };
    let observed = match (owned, candidate) {
        (Some(state), Some(value)) if candidate_matches(value, state) => Some(state),
        (None, None) => None,
        _ => return Err(Refusal::CandidateMismatch),
    };
    let after =
        desired_state(spec, operation, owned, observed, false).map_err(|_| Refusal::Policy)?;
    if after.as_ref() == observed {
        return Err(Refusal::NoChange);
    }
    let mut environment = vec![("NS_FW_ID", name(spec))];
    let script = match operation {
        Operation::Create => {
            environment.extend([
                ("NS_FW_DESCRIPTION", spec.description.clone()),
                ("NS_FW_PROFILE", profile(spec).into()),
                ("NS_FW_PROTOCOL", protocol(spec).into()),
                ("NS_FW_PORT", spec.port.to_string()),
                ("NS_FW_SOURCE", address(spec)),
            ]);
            CREATE
        }
        Operation::Enable => ENABLE,
        Operation::Disable => DISABLE,
        Operation::Delete => DELETE,
    };
    Ok(Preview {
        script,
        environment,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    fn fixture() -> RuleState {
        RuleState {
            enabled: true,
            spec: RuleSpec {
                id: Uuid::from_u128(1),
                protocol: Protocol::Tcp,
                profile: Profile::Private,
                port: 9507,
                source: Source::PrivateNetwork("192.168.50.3".parse().unwrap(), 32),
                description: "Synthetic 'quoted' fixture".into(),
            },
        }
    }
    fn candidate(state: &RuleState) -> Candidate {
        let id = name(&state.spec);
        let any = || vec!["Any".into()];
        Candidate {
            id: id.clone(),
            name: id,
            description: state.spec.description.clone(),
            enabled: if state.enabled { "True" } else { "False" }.into(),
            direction: "Inbound".into(),
            action: "Allow".into(),
            profile: "Private".into(),
            edge_traversal: "Block".into(),
            loose_source_mapping: "False".into(),
            local_only_mapping: "False".into(),
            protocol: "6".into(),
            local_ports: vec!["9507".into()],
            remote_ports: any(),
            local_addresses: any(),
            remote_addresses: vec!["192.168.50.3/32".into()],
            program: "Any".into(),
            package: "Any".into(),
            service: "Any".into(),
            interface_aliases: any(),
            interface_types: any(),
            authentication: "NotRequired".into(),
            encryption: "NotRequired".into(),
            override_block_rules: "False".into(),
            local_user: "Any".into(),
            remote_user: "Any".into(),
            remote_machine: "Any".into(),
            icmp_types: any(),
            dynamic_target: "Any".into(),
        }
    }
    #[test]
    fn all_four_previews_are_fixed_and_nonexecuting() {
        let state = fixture();
        let plan = prepare_preview(&state.spec, Operation::Create, None, None).unwrap();
        assert!(plan.script().contains("New-NetFirewallRule"));
        assert!(plan.script().contains("-WhatIf"));
        assert!(!plan.script().contains(&state.spec.description));
        assert!(plan
            .environment()
            .iter()
            .any(|(k, v)| *k == "NS_FW_DESCRIPTION" && v == &state.spec.description));
        for (operation, enabled, command) in [
            (Operation::Enable, false, "-Enabled True"),
            (Operation::Disable, true, "-Enabled False"),
            (Operation::Delete, true, "Remove-NetFirewallRule"),
        ] {
            let state = RuleState {
                enabled,
                ..fixture()
            };
            let value = candidate(&state);
            let record = Record::Owned(state.clone());
            let plan =
                prepare_preview(&state.spec, operation, Some(&record), Some(&value)).unwrap();
            assert!(plan.script().contains(command));
            assert!(plan.script().contains("-WhatIf"));
            assert_eq!(plan.environment().len(), 1);
        }
    }
    #[test]
    fn refuses_foreign_changed_missing_and_pending() {
        let state = fixture();
        let record = Record::Owned(state.clone());
        let mut value = candidate(&state);
        assert!(candidate_matches(&value, &state));
        assert_eq!(
            prepare_preview(&state.spec, Operation::Delete, None, Some(&value)),
            Err(Refusal::CandidateMismatch)
        );
        assert_eq!(
            prepare_preview(&state.spec, Operation::Delete, Some(&record), None),
            Err(Refusal::CandidateMismatch)
        );
        assert_eq!(
            prepare_preview(&state.spec, Operation::Enable, Some(&record), Some(&value)),
            Err(Refusal::NoChange)
        );
        value.program = "C:\\Other.exe".into();
        assert_eq!(
            prepare_preview(&state.spec, Operation::Delete, Some(&record), Some(&value)),
            Err(Refusal::CandidateMismatch)
        );
        let pending = Record::Pending {
            before: None,
            after: Some(state.clone()),
        };
        assert_eq!(
            prepare_preview(&state.spec, Operation::Delete, Some(&pending), Some(&value)),
            Err(Refusal::Pending)
        );
    }
    #[test]
    fn rejects_unknown_filters_and_broadened_source() {
        let state = fixture();
        let mut value = candidate(&state);
        value.remote_addresses = vec!["Any".into()];
        assert!(!candidate_matches(&value, &state));
        let mut value = candidate(&state);
        value.package.clear();
        assert!(!candidate_matches(&value, &state));
        let mut value = candidate(&state);
        value.interface_types.push("Wireless".into());
        assert!(!candidate_matches(&value, &state));
    }
}
