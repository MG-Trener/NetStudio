//! Read-only Windows adapter inventory. No commands that mutate settings.
use crate::diagnostics::ReadError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub status: String,
    pub mac: String,
    pub physical: bool,
    pub dhcp: Option<String>,
    pub dns: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Address {
    pub index: u32,
    pub ip: String,
    pub prefix: u8,
    pub state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Neighbor {
    pub index: u32,
    pub ip: String,
    pub mac: String,
    pub state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    pub index: u32,
    pub destination: String,
    pub gateway: String,
    pub metric: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub adapters: Vec<Adapter>,
    pub addresses: Vec<Address>,
    pub neighbors: Vec<Neighbor>,
    pub routes: Vec<Route>,
    pub truncated: bool,
}

#[cfg(windows)]
pub async fn inventory() -> Result<Inventory, ReadError> {
    use std::path::PathBuf;
    let root = PathBuf::from(std::env::var_os("SystemRoot").ok_or(ReadError::Unsupported)?);
    if !root.is_absolute() { return Err(ReadError::Unsupported); }
    let executable = root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if !executable.is_file() { return Err(ReadError::Unsupported); }
    // Fixed command; no user text, no elevation, no outbound probe.
    let script = r#"
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)
$physical=@(Get-NetAdapter -Physical | ForEach-Object {[uint32]$_.ifIndex})
$ipif=@(Get-NetIPInterface -AddressFamily IPv4)
$dns=@(Get-DnsClientServerAddress)
$a=@(Get-NetAdapter -IncludeHidden | ForEach-Object {
  $n=$_; $i=[uint32]$n.ifIndex
  $v4=$ipif | Where-Object {$_.InterfaceIndex -eq $i} | Select-Object -First 1
  [pscustomobject]@{index=$i;name=[string]$n.Name;description=[string]$n.InterfaceDescription;status=[string]$n.Status;mac=[string]$n.MacAddress;physical=($physical -contains $i);dhcp=if($v4){[string]$v4.Dhcp}else{$null};dns=@($dns | Where-Object {$_.InterfaceIndex -eq $i} | ForEach-Object {$_.ServerAddresses} | Where-Object {$_} | ForEach-Object {[string]$_})}
})
$b=@(Get-NetIPAddress | ForEach-Object {[pscustomobject]@{index=[uint32]$_.InterfaceIndex;ip=[string]$_.IPAddress;prefix=[uint8]$_.PrefixLength;state=[string]$_.AddressState}})
$c=@(Get-NetNeighbor | ForEach-Object {[pscustomobject]@{index=[uint32]$_.InterfaceIndex;ip=[string]$_.IPAddress;mac=[string]$_.LinkLayerAddress;state=[string]$_.State}})
$d=@(Get-NetRoute | ForEach-Object {[pscustomobject]@{index=[uint32]$_.InterfaceIndex;destination=[string]$_.DestinationPrefix;gateway=[string]$_.NextHop;metric=[uint32]$_.RouteMetric}})
$truncated=($a.Count -gt 256 -or $b.Count -gt 4096 -or $c.Count -gt 4096 -or $d.Count -gt 4096)
ConvertTo-Json -InputObject ([pscustomobject]@{adapters=@($a | Select-Object -First 256);addresses=@($b | Select-Object -First 4096);neighbors=@($c | Select-Object -First 4096);routes=@($d | Select-Object -First 4096);truncated=$truncated}) -Depth 6 -Compress
"#;
    let raw = crate::diagnostics::run_with_env(executable, &["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script], &[]).await?;
    let value: Inventory = serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|_| ReadError::InvalidOutput)?;
    if value.adapters.len() > 256 || value.addresses.len() > 4096 || value.neighbors.len() > 4096 || value.routes.len() > 4096 {
        return Err(ReadError::TooLarge);
    }
    Ok(value)
}

#[cfg(not(windows))]
pub async fn inventory() -> Result<Inventory, ReadError> {
    Err(ReadError::Unsupported)
}
