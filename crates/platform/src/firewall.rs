//! Read-only Windows Firewall inventory. No change commands or elevation.
use crate::diagnostics::ReadError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: String,
    pub enabled: String,
    pub default_inbound: String,
    pub default_outbound: String,
    pub allow_local_rules: String,
    pub allow_inbound_rules: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: String,
    pub direction: String,
    pub action: String,
    pub profile: String,
    pub source_type: String,
    pub policy_source: String,
    pub protocol: String,
    pub local_ports: Vec<String>,
    pub remote_ports: Vec<String>,
    pub local_addresses: Vec<String>,
    pub remote_addresses: Vec<String>,
    pub filters_known: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub profiles: Vec<Profile>,
    pub rules: Vec<Rule>,
    pub total: usize,
    pub truncated: bool,
    pub filters_incomplete: bool,
}
#[cfg(windows)]
pub async fn inventory() -> Result<Inventory, ReadError> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(ReadError::Unsupported)?);
    if !root.is_absolute() {
        return Err(ReadError::Unsupported);
    }
    let exe = root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if !exe.is_file() {
        return Err(ReadError::Unsupported);
    }
    // Query active policy, then associate bulk filters by InstanceID. Missing
    // or ambiguous associations are explicitly unknown; never infer Any.
    let script = r#"
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)
$p=@(Get-NetFirewallProfile -PolicyStore ActiveStore | ForEach-Object {
  [pscustomobject]@{name=[string]$_.Name;enabled=[string]$_.Enabled;defaultInbound=[string]$_.DefaultInboundAction;defaultOutbound=[string]$_.DefaultOutboundAction;allowLocalRules=[string]$_.AllowLocalFirewallRules;allowInboundRules=[string]$_.AllowInboundRules}
})
$all=@(Get-NetFirewallRule -PolicyStore ActiveStore)
$ports=@{};$addresses=@{};$incomplete=$false
try {
  Get-NetFirewallPortFilter -PolicyStore ActiveStore | ForEach-Object {
    $k=[string]$_.InstanceID
    if($k){if($ports.ContainsKey($k)){$ports[$k]=$null}else{$ports[$k]=$_}}
  }
  Get-NetFirewallAddressFilter -PolicyStore ActiveStore | ForEach-Object {
    $k=[string]$_.InstanceID
    if($k){if($addresses.ContainsKey($k)){$addresses[$k]=$null}else{$addresses[$k]=$_}}
  }
} catch {$incomplete=$true}
$r=@($all | Select-Object -First 1500 | ForEach-Object {
  $rule=$_;$k=[string]$rule.InstanceID;$pf=$ports[$k];$af=$addresses[$k]
  $known=($null -ne $pf -and $null -ne $af)
  if(-not $known){$incomplete=$true}
  [pscustomobject]@{
    id=[string]$rule.Name;name=[string]$rule.DisplayName;enabled=[string]$rule.Enabled;direction=[string]$rule.Direction;action=[string]$rule.Action;profile=[string]$rule.Profile;sourceType=[string]$rule.PolicyStoreSourceType;policySource=[string]$rule.PolicyStoreSource;
    protocol=if($known){[string]$pf.Protocol}else{''};
    localPorts=@(if($known){$pf.LocalPort | ForEach-Object {[string]$_}});remotePorts=@(if($known){$pf.RemotePort | ForEach-Object {[string]$_}});
    localAddresses=@(if($known){$af.LocalAddress | ForEach-Object {[string]$_}});remoteAddresses=@(if($known){$af.RemoteAddress | ForEach-Object {[string]$_}});filtersKnown=$known
  }
})
# Some PowerShell pipeline scopes do not propagate assignment; derive final flag.
$incomplete=$incomplete -or (@($r | Where-Object {-not $_.filtersKnown}).Count -gt 0)
ConvertTo-Json -InputObject ([pscustomobject]@{profiles=$p;rules=$r;total=$all.Count;truncated=($all.Count -gt 1500);filtersIncomplete=$incomplete}) -Depth 6 -Compress
"#;
    let raw = crate::diagnostics::run_with_env(
        exe,
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ],
        &[],
    )
    .await?;
    let value: Inventory = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|_| ReadError::InvalidOutput)?;
    if value.profiles.len() > 3 || value.rules.len() > 1500 || value.total < value.rules.len() {
        return Err(ReadError::InvalidOutput);
    }
    Ok(value)
}
#[cfg(not(windows))]
pub async fn inventory() -> Result<Inventory, ReadError> {
    Err(ReadError::Unsupported)
}

// Candidate evidence only. Never use this as a trusted ownership receipt.
// The ordinary desktop inventory is intentionally not used for this query.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: String,
    pub direction: String,
    pub action: String,
    pub profile: String,
    pub edge_traversal: String,
    pub loose_source_mapping: String,
    pub local_only_mapping: String,
    pub protocol: String,
    pub local_ports: Vec<String>,
    pub remote_ports: Vec<String>,
    pub local_addresses: Vec<String>,
    pub remote_addresses: Vec<String>,
    pub program: String,
    pub package: String,
    pub service: String,
    pub interface_aliases: Vec<String>,
    pub interface_types: Vec<String>,
    pub authentication: String,
    pub encryption: String,
    pub override_block_rules: String,
    pub local_user: String,
    pub remote_user: String,
    pub remote_machine: String,
    pub icmp_types: Vec<String>,
    pub dynamic_target: String,
}

#[cfg(any(windows, test))]
fn candidate_name(id: &str) -> bool {
    let Some(uuid) = id.strip_prefix("NetStudio-") else {
        return false;
    };
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
        && uuid != "00000000-0000-0000-0000-000000000000"
}

#[cfg(any(windows, test))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CandidateReply {
    rules: Vec<Candidate>,
}

#[cfg(any(windows, test))]
fn decode_candidate(raw: &str, id: &str) -> Result<Option<Candidate>, ReadError> {
    if !candidate_name(id) {
        return Err(ReadError::InvalidOutput);
    }
    let result: CandidateReply = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|_| ReadError::InvalidOutput)?;
    match result.rules.as_slice() {
        [] => Ok(None),
        [rule] if rule.id.eq_ignore_ascii_case(id) => Ok(Some(rule.clone())),
        _ => Err(ReadError::InvalidOutput),
    }
}

/// Experimental read-only exact-name PersistentStore inspection.
/// A successful result is provider evidence, not proof of effective policy,
/// ownership, completeness of all Windows conditions or permission to mutate.
/// No caller in the desktop IPC or helper executable yet.
#[cfg(windows)]
pub async fn inspect_candidate(id: &str) -> Result<Option<Candidate>, ReadError> {
    if !candidate_name(id) {
        return Err(ReadError::InvalidOutput);
    }
    let root =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(ReadError::Unsupported)?);
    if !root.is_absolute() {
        return Err(ReadError::Unsupported);
    }
    let exe = root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if !exe.is_file() {
        return Err(ReadError::Unsupported);
    }
    // Read the store successfully before declaring absence. Never suppress
    // provider failures as "not found". No interpolation into PowerShell code.
    let script = r#"
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)
$id=$env:NETSTUDIO_FIREWALL_CANDIDATE
if($id -notmatch '\ANetStudio-[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\z'){throw 'Invalid ID'}
function One($items){if(@($items).Count -ne 1){throw 'Ambiguous or missing filter'};return $items[0]}
$matches=@(Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object {$_.Name -eq $id} | Select-Object -First 2)
if($matches.Count -gt 1){throw 'Ambiguous rule'}
$rows=@(foreach($r in $matches){
  $p=One @($r | Get-NetFirewallPortFilter)
  $a=One @($r | Get-NetFirewallAddressFilter)
  $app=One @($r | Get-NetFirewallApplicationFilter)
  $svc=One @($r | Get-NetFirewallServiceFilter)
  $iface=One @($r | Get-NetFirewallInterfaceFilter)
  $itype=One @($r | Get-NetFirewallInterfaceTypeFilter)
  $sec=One @($r | Get-NetFirewallSecurityFilter)
  [pscustomobject]@{
    id=[string]$r.Name;name=[string]$r.DisplayName;description=[string]$r.Description;
    enabled=[string]$r.Enabled;direction=[string]$r.Direction;action=[string]$r.Action;profile=[string]$r.Profile;
    edgeTraversal=[string]$r.EdgeTraversalPolicy;looseSourceMapping=[string]$r.LooseSourceMapping;localOnlyMapping=[string]$r.LocalOnlyMapping;
    protocol=[string]$p.Protocol;localPorts=@($p.LocalPort | ForEach-Object {[string]$_});remotePorts=@($p.RemotePort | ForEach-Object {[string]$_});
    localAddresses=@($a.LocalAddress | ForEach-Object {[string]$_});remoteAddresses=@($a.RemoteAddress | ForEach-Object {[string]$_});
    program=[string]$app.Program;package=[string]$app.Package;service=[string]$svc.Service;
    interfaceAliases=@($iface.InterfaceAlias | ForEach-Object {[string]$_});interfaceTypes=@($itype.InterfaceType | ForEach-Object {[string]$_});
    authentication=[string]$sec.Authentication;encryption=[string]$sec.Encryption;overrideBlockRules=[string]$sec.OverrideBlockRules;
    localUser=[string]$sec.LocalUser;remoteUser=[string]$sec.RemoteUser;remoteMachine=[string]$sec.RemoteMachine;
    icmpTypes=@($p.IcmpType | ForEach-Object {[string]$_});dynamicTarget=[string]$p.DynamicTarget
  }
})
ConvertTo-Json -InputObject ([pscustomobject]@{rules=$rows}) -Depth 5 -Compress
"#;
    let raw = crate::diagnostics::run_with_env(
        exe,
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ],
        &[("NETSTUDIO_FIREWALL_CANDIDATE", id)],
    )
    .await?;
    decode_candidate(&raw, id)
}

#[cfg(not(windows))]
pub async fn inspect_candidate(_: &str) -> Result<Option<Candidate>, ReadError> {
    Err(ReadError::Unsupported)
}

#[cfg(test)]
mod candidate_tests {
    use super::*;
    const ID: &str = "NetStudio-00112233-4455-6677-8899-aabbccddeeff";
    #[test]
    fn candidate_scope_and_absence() {
        for id in [
            "*",
            "NetStudio-*",
            "NetStudio-00000000-0000-0000-0000-000000000000",
            "NetStudio-00112233-4455-6677-8899-aabbccddeef;",
        ] {
            assert!(!candidate_name(id));
            assert!(decode_candidate(r#"{"rules":[]}"#, id).is_err());
        }
        assert!(candidate_name(ID));
        assert!(decode_candidate(r#"{"rules":[]}"#, ID).unwrap().is_none());
        assert!(decode_candidate(r#"{"rules":[{"id":"wrong"}]}"#, ID).is_err());
        assert!(decode_candidate(r#"{"rules":null}"#, ID).is_err());
    }
}
