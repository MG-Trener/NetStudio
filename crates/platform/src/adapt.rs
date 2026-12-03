//! Read-only Windows adapter inventory. No commands that mutate settings.
use crate::diagnostics::ReadError;
use serde::{Deserialize, Serialize};

pub mod trial;
pub mod trial_review;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub index: u32,
    pub name: String,
    pub guid: String,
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
    if !root.is_absolute() {
        return Err(ReadError::Unsupported);
    }
    let executable = root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if !executable.is_file() {
        return Err(ReadError::Unsupported);
    }
    // Fixed command; no user text, no elevation, no outbound probe.
    let script = r#"
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)
# Optional inventory categories can fail independently (including no matching adapters).
# Incomplete data is explicitly marked so planning/ARP cannot use it.
$script:partial=$false
function Read-Category([scriptblock]$query) {
  try { & $query } catch { $script:partial=$true }
}
$net=@(Read-Category {Get-NetAdapter -IncludeHidden})
$ipif=@(Read-Category {Get-NetIPInterface -AddressFamily IPv4})
$dns=@(Read-Category {Get-DnsClientServerAddress})
$a=@($net | ForEach-Object {
  $n=$_; $i=[uint32]$n.ifIndex
  $v4=$ipif | Where-Object {$_.InterfaceIndex -eq $i} | Select-Object -First 1
  if($null -eq $n.HardwareInterface){$script:partial=$true}
  [pscustomobject]@{index=$i;name=[string]$n.Name;guid=[string]$n.InterfaceGuid;description=[string]$n.InterfaceDescription;status=[string]$n.Status;mac=[string]$n.MacAddress;physical=($n.HardwareInterface -eq $true);dhcp=$(if($v4){[string]$v4.Dhcp}else{$null});dns=@($dns | Where-Object {$_.InterfaceIndex -eq $i} | ForEach-Object {$_.ServerAddresses} | Where-Object {$_} | ForEach-Object {[string]$_})}
})
$b=@(Read-Category {Get-NetIPAddress | ForEach-Object {[pscustomobject]@{index=[uint32]$_.InterfaceIndex;ip=[string]$_.IPAddress;prefix=[uint8]$_.PrefixLength;state=[string]$_.AddressState}}})
$c=@(Read-Category {Get-NetNeighbor | ForEach-Object {[pscustomobject]@{index=[uint32]$_.InterfaceIndex;ip=[string]$_.IPAddress;mac=[string]$_.LinkLayerAddress;state=[string]$_.State}}})
$d=@(Read-Category {Get-NetRoute | ForEach-Object {[pscustomobject]@{index=[uint32]$_.InterfaceIndex;destination=[string]$_.DestinationPrefix;gateway=[string]$_.NextHop;metric=[uint32]$_.RouteMetric}}})
$truncated=($script:partial -or $a.Count -eq 0 -or $a.Count -gt 256 -or $b.Count -gt 4096 -or $c.Count -gt 4096 -or $d.Count -gt 4096)
ConvertTo-Json -InputObject ([pscustomobject]@{adapters=@($a | Select-Object -First 256);addresses=@($b | Select-Object -First 4096);neighbors=@($c | Select-Object -First 4096);routes=@($d | Select-Object -First 4096);truncated=$truncated}) -Depth 6 -Compress
"#;
    let raw = crate::diagnostics::run_with_env(
        executable,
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
    if value.adapters.len() > 256
        || value.addresses.len() > 4096
        || value.neighbors.len() > 4096
        || value.routes.len() > 4096
    {
        return Err(ReadError::TooLarge);
    }
    Ok(value)
}

#[cfg(not(windows))]
pub async fn inventory() -> Result<Inventory, ReadError> {
    Err(ReadError::Unsupported)
}

/// Resolve one on-link IPv4 neighbor using the Windows IP Helper API.
/// SendARP can update the OS neighbor cache. No adapter setting is changed.
/// The caller must validate the source address and on-link scope first.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArpObservation {
    pub mac: Option<String>,
    pub code: u32,
}

#[cfg(windows)]
pub fn arp_observe(source: std::net::Ipv4Addr, target: std::net::Ipv4Addr) -> ArpObservation {
    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        fn SendARP(dest_ip: u32, src_ip: u32, mac: *mut u32, length: *mut u32) -> u32;
    }
    // IPAddr uses network-order bytes; aligned 8-byte buffer per API contract.
    let mut buffer = [0u32; 2];
    let mut length = 6u32;
    let code = unsafe {
        SendARP(
            u32::from_ne_bytes(target.octets()),
            u32::from_ne_bytes(source.octets()),
            buffer.as_mut_ptr(),
            &mut length,
        )
    };
    let bytes = [buffer[0].to_ne_bytes(), buffer[1].to_ne_bytes()].concat();
    let mac = if code == 0 && length == 6 && bytes[..6].iter().any(|b| *b != 0) && bytes[0] & 1 == 0
    {
        Some(
            bytes[..6]
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(":"),
        )
    } else {
        None
    };
    ArpObservation { mac, code }
}

#[cfg(not(windows))]
pub fn arp_observe(_source: std::net::Ipv4Addr, _target: std::net::Ipv4Addr) -> ArpObservation {
    ArpObservation {
        mac: None,
        code: 50,
    }
}
