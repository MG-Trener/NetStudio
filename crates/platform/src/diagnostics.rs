//! Read-only local network inventory. No network probes, elevation or arbitrary commands.
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};
use tokio::{io::AsyncReadExt, process::Command};

const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;
const ROW_LIMIT: usize = 5000;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    Interfaces,
    Connections,
    Routes,
    Neighbors,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    pub name: String,
    pub index: u32,
    pub mac: Option<String>,
    pub state: Option<String>,
    pub mtu: Option<u32>,
    pub addresses: Vec<String>,
    pub gateways: Vec<String>,
    pub dns: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub protocol: String,
    pub local: String,
    pub remote: Option<String>,
    pub state: String,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Route {
    pub destination: String,
    pub gateway: Option<String>,
    pub interface: Option<String>,
    pub metric: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Neighbor {
    pub ip: String,
    pub mac: Option<String>,
    pub interface: Option<String>,
    pub state: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", content = "rows", rename_all = "snake_case")]
pub enum Rows {
    Interfaces(Vec<Interface>),
    Connections(Vec<Connection>),
    Routes(Vec<Route>),
    Neighbors(Vec<Neighbor>),
}

impl Rows {
    fn len(&self) -> usize {
        match self {
            Self::Interfaces(v) => v.len(),
            Self::Connections(v) => v.len(),
            Self::Routes(v) => v.len(),
            Self::Neighbors(v) => v.len(),
        }
    }
    fn truncate(&mut self) {
        match self {
            Self::Interfaces(v) => v.truncate(ROW_LIMIT),
            Self::Connections(v) => v.truncate(ROW_LIMIT),
            Self::Routes(v) => v.truncate(ROW_LIMIT),
            Self::Neighbors(v) => v.truncate(ROW_LIMIT),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub source: &'static str,
    pub truncated: bool,
    pub data: Rows,
}

#[derive(Debug)]
pub enum ReadError {
    Unsupported,
    Failed,
    Timeout,
    TooLarge,
    InvalidOutput,
}

impl ReadError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Failed => "diagnostics_failed",
            Self::Timeout => "timeout",
            Self::TooLarge => "output_limit",
            Self::InvalidOutput => "invalid_output",
        }
    }
}

async fn run(path: PathBuf, args: &[&str]) -> Result<String, ReadError> {
    run_with_env(path, args, &[]).await
}

pub(crate) async fn run_with_env(
    path: PathBuf,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<String, ReadError> {
    let mut command = Command::new(path);
    command
        .args(args)
        .envs(env.iter().copied())
        .env("LC_ALL", "C")
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = command.spawn().map_err(|_| ReadError::Failed)?;
    let stdout = child.stdout.take().ok_or(ReadError::Failed)?;
    let result = tokio::time::timeout(Duration::from_secs(20), async {
        let mut bytes = Vec::new();
        stdout
            .take((OUTPUT_LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| ReadError::Failed)?;
        if bytes.len() > OUTPUT_LIMIT {
            return Err(ReadError::TooLarge);
        }
        if !child.wait().await.map_err(|_| ReadError::Failed)?.success() {
            return Err(ReadError::Failed);
        }
        String::from_utf8(bytes).map_err(|_| ReadError::InvalidOutput)
    })
    .await;
    result.map_err(|_| ReadError::Timeout)?
}

fn json<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, ReadError> {
    serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|_| ReadError::InvalidOutput)
}

#[cfg(any(target_os = "linux", test))]
mod linux {
    use super::*;

    #[derive(Deserialize)]
    struct IpAddress {
        local: String,
        prefixlen: u8,
    }

    #[derive(Deserialize)]
    struct IpInterface {
        ifindex: u32,
        ifname: String,
        address: Option<String>,
        operstate: Option<String>,
        mtu: Option<u32>,
        #[serde(default)]
        addr_info: Vec<IpAddress>,
    }

    #[derive(Deserialize)]
    struct IpRoute {
        dst: Option<String>,
        gateway: Option<String>,
        dev: Option<String>,
        metric: Option<u32>,
    }

    #[derive(Deserialize)]
    struct IpNeighbor {
        dst: String,
        lladdr: Option<String>,
        dev: Option<String>,
        #[serde(default)]
        state: Vec<String>,
    }

    pub fn interfaces(raw: &str, routes: &[Route]) -> Result<Vec<Interface>, ReadError> {
        let items: Vec<IpInterface> = json(raw)?;
        Ok(items
            .into_iter()
            .map(|item| Interface {
                gateways: routes
                    .iter()
                    .filter(|route| {
                        route.interface.as_deref() == Some(item.ifname.as_str())
                            && matches!(
                                route.destination.as_str(),
                                "default" | "0.0.0.0/0" | "::/0"
                            )
                    })
                    .filter_map(|route| route.gateway.clone())
                    .collect(),
                name: item.ifname,
                index: item.ifindex,
                mac: item.address,
                state: item.operstate,
                mtu: item.mtu,
                addresses: item
                    .addr_info
                    .into_iter()
                    .map(|address| format!("{}/{}", address.local, address.prefixlen))
                    .collect(),
                // System resolver may be global or managed by systemd-resolved;
                // do not misattribute /etc/resolv.conf to an interface.
                dns: Vec::new(),
            })
            .collect())
    }

    pub fn routes(raw: &str) -> Result<Vec<Route>, ReadError> {
        let items: Vec<IpRoute> = json(raw)?;
        Ok(items
            .into_iter()
            .map(|item| Route {
                destination: item.dst.unwrap_or_else(|| "default".into()),
                gateway: item.gateway,
                interface: item.dev,
                metric: item.metric,
            })
            .collect())
    }

    pub fn neighbors(raw: &str) -> Result<Vec<Neighbor>, ReadError> {
        let items: Vec<IpNeighbor> = json(raw)?;
        Ok(items
            .into_iter()
            .map(|item| Neighbor {
                ip: item.dst,
                mac: item.lladdr,
                interface: item.dev,
                state: (!item.state.is_empty()).then(|| item.state.join(", ")),
            })
            .collect())
    }

    pub fn connections(raw: &str) -> Result<Vec<Connection>, ReadError> {
        let mut rows = Vec::new();
        for line in raw.lines().filter(|line| !line.trim().is_empty()) {
            // ss -H -n -t -u -a -p: Netid State Recv-Q Send-Q Local Peer [Process]
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() < 6 || !matches!(fields[0], "tcp" | "udp") {
                return Err(ReadError::InvalidOutput);
            }
            let owner = (fields.len() > 6).then(|| fields[6..].join(" "));
            rows.push(Connection {
                protocol: fields[0].to_uppercase(),
                state: fields[1].into(),
                local: fields[4].into(),
                remote: (!matches!(fields[5], "*:*" | "0.0.0.0:*" | "[::]:*"))
                    .then(|| fields[5].into()),
                owner,
            });
        }
        Ok(rows)
    }

    #[cfg(target_os = "linux")]
    fn path(name: &str) -> Result<PathBuf, ReadError> {
        ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
            .into_iter()
            .map(|dir| PathBuf::from(dir).join(name))
            .find(|path| path.is_file())
            .ok_or(ReadError::Unsupported)
    }

    #[cfg(target_os = "linux")]
    async fn all_routes() -> Result<Vec<Route>, ReadError> {
        let path = path("ip")?;
        let (v4, v6) = tokio::try_join!(
            run(
                path.clone(),
                &["-j", "-4", "route", "show", "table", "main"]
            ),
            run(path, &["-j", "-6", "route", "show", "table", "main"])
        )?;
        let mut all = routes(&v4)?;
        all.extend(routes(&v6)?);
        Ok(all)
    }

    #[cfg(target_os = "linux")]
    pub async fn read(view: View) -> Result<(&'static str, Rows), ReadError> {
        match view {
            View::Interfaces => {
                let raw = run(path("ip")?, &["-j", "address", "show"]).await?;
                let routes = all_routes().await?;
                Ok((
                    "ip address + ip route",
                    Rows::Interfaces(interfaces(&raw, &routes)?),
                ))
            }
            View::Connections => {
                let raw = run(path("ss")?, &["-H", "-n", "-t", "-u", "-a", "-p"]).await?;
                Ok(("ss", Rows::Connections(connections(&raw)?)))
            }
            View::Routes => Ok(("ip route (main)", Rows::Routes(all_routes().await?))),
            View::Neighbors => {
                let raw = run(path("ip")?, &["-j", "neigh", "show"]).await?;
                Ok(("ip neigh", Rows::Neighbors(neighbors(&raw)?)))
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;

    pub async fn read(view: View) -> Result<(&'static str, Rows), ReadError> {
        let root = PathBuf::from(std::env::var_os("SystemRoot").ok_or(ReadError::Unsupported)?);
        if !root.is_absolute() {
            return Err(ReadError::Unsupported);
        }
        let executable = root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
        if !executable.is_file() {
            return Err(ReadError::Unsupported);
        }
        // Scripts are constants. No input or remote target is interpolated.
        let script = match view {
            View::Interfaces => {
                r#"$a=@(Get-NetIPConfiguration -All | ForEach-Object { $i=$_; $idx=$i.InterfaceIndex; $adapter=$i.NetAdapter; $mtu=$null; $m=Get-NetIPInterface -InterfaceIndex $idx -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -First 1; if($null -ne $m){$mtu=[uint32]$m.NlMtu}; [pscustomobject]@{name=[string]$i.InterfaceAlias;index=[uint32]$idx;mac=if($adapter -and $adapter.MacAddress){[string]$adapter.MacAddress}else{$null};state=if($adapter){[string]$adapter.Status}else{$null};mtu=$mtu;addresses=@(@($i.IPv4Address)+@($i.IPv6Address) | Where-Object {$_ -and $_.IPAddress} | ForEach-Object {"$($_.IPAddress)/$($_.PrefixLength)"});gateways=@(@($i.IPv4DefaultGateway)+@($i.IPv6DefaultGateway) | Where-Object {$_ -and $_.NextHop} | ForEach-Object {[string]$_.NextHop});dns=@($i.DNSServer | ForEach-Object {$_.ServerAddresses} | Where-Object {$_} | ForEach-Object {[string]$_})} });"#
            }
            View::Connections => {
                r#"$a=@(); $names=@{}; Get-Process -ErrorAction SilentlyContinue | ForEach-Object {$names[[int]$_.Id]=$_.ProcessName}; $a+=@(Get-NetTCPConnection | ForEach-Object {$p=[int]$_.OwningProcess; [pscustomobject]@{protocol='TCP';local=('{0}:{1}' -f ('['+$_.LocalAddress+']'),$_.LocalPort);remote=if($_.State.ToString() -eq 'Listen'){$null}else{('{0}:{1}' -f ('['+$_.RemoteAddress+']'),$_.RemotePort)};state=$_.State.ToString();owner=if($p -gt 0){("$p / "+$names[$p]).TrimEnd(' ','/')}else{$null}}}); $a+=@(Get-NetUDPEndpoint | ForEach-Object {$p=[int]$_.OwningProcess; [pscustomobject]@{protocol='UDP';local=('{0}:{1}' -f ('['+$_.LocalAddress+']'),$_.LocalPort);remote=$null;state='UNCONN';owner=if($p -gt 0){("$p / "+$names[$p]).TrimEnd(' ','/')}else{$null}}});"#
            }
            View::Routes => {
                r#"$a=@(Get-NetRoute | ForEach-Object {[pscustomobject]@{destination=[string]$_.DestinationPrefix;gateway=[string]$_.NextHop;interface=[string]$_.InterfaceAlias;metric=[uint32]$_.RouteMetric}});"#
            }
            View::Neighbors => {
                r#"$a=@(Get-NetNeighbor | ForEach-Object {[pscustomobject]@{ip=[string]$_.IPAddress;mac=if($_.LinkLayerAddress){[string]$_.LinkLayerAddress}else{$null};interface=[string]$_.InterfaceAlias;state=$_.State.ToString()}});"#
            }
        };
        let script = format!(
            "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); {script} ConvertTo-Json -InputObject @($a) -Depth 5 -Compress"
        );
        let raw = run(
            executable,
            &[
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &script,
            ],
        )
        .await?;
        let rows = match view {
            View::Interfaces => Rows::Interfaces(json(&raw)?),
            View::Connections => Rows::Connections(json(&raw)?),
            View::Routes => Rows::Routes(json(&raw)?),
            View::Neighbors => Rows::Neighbors(json(&raw)?),
        };
        Ok(("Windows NetTCPIP / NetAdapter", rows))
    }
}

pub async fn snapshot(view: View) -> Result<Snapshot, ReadError> {
    #[cfg(target_os = "linux")]
    let (source, mut data) = linux::read(view).await?;
    #[cfg(target_os = "windows")]
    let (source, mut data) = windows::read(view).await?;
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    return Err(ReadError::Unsupported);
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let truncated = data.len() > ROW_LIMIT;
        data.truncate();
        Ok(Snapshot {
            source,
            truncated,
            data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_interface_and_route() {
        let routes =
            linux::routes(r#"[{"dst":"default","gateway":"192.0.2.1","dev":"eth0","metric":100}]"#)
                .unwrap();
        let result = linux::interfaces(r#"[{"ifindex":2,"ifname":"eth0","operstate":"UP","mtu":1500,"addr_info":[{"local":"192.0.2.2","prefixlen":24}]}]"#, &routes).unwrap();
        assert_eq!(result[0].addresses, ["192.0.2.2/24"]);
        assert_eq!(result[0].gateways, ["192.0.2.1"]);
        assert!(result[0].mac.is_none());
    }

    #[test]
    fn linux_connections_keep_states_and_unknown_owner() {
        let rows = linux::connections("tcp LISTEN 0 128 127.0.0.1:5432 0.0.0.0:* users:((\"postgres\",pid=42,fd=3))\nudp UNCONN 0 0 *:5353 *:*\n").unwrap();
        assert_eq!(rows[0].state, "LISTEN");
        assert!(rows[0].owner.as_deref().unwrap().contains("pid=42"));
        assert!(rows[1].owner.is_none());
        assert!(rows[1].remote.is_none());
        assert!(linux::connections("malformed").is_err());
    }

    #[test]
    fn neighbors_do_not_invent_mac() {
        let rows =
            linux::neighbors(r#"[{"dst":"192.0.2.1","dev":"eth0","state":["FAILED"]}]"#).unwrap();
        assert_eq!(rows[0].state.as_deref(), Some("FAILED"));
        assert!(rows[0].mac.is_none());
    }

    #[tokio::test]
    #[ignore = "requires native OS networking utilities"]
    async fn native_inventory() {
        for view in [
            View::Interfaces,
            View::Connections,
            View::Routes,
            View::Neighbors,
        ] {
            let result = snapshot(view).await.unwrap();
            assert!(!result.source.is_empty());
            if matches!(view, View::Interfaces) {
                assert!(result.data.len() > 0);
            }
        }
    }
}
