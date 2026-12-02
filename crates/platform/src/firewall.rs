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
