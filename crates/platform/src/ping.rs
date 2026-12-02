use serde::Serialize;
use std::{net::IpAddr, path::PathBuf, time::Duration};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PingStatus {
    Reply,
    Timeout,
    Unreachable,
    NoReply,
    Error,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PingResult {
    pub status: PingStatus,
    pub rtt_ms: Option<f64>,
}

impl PingResult {
    fn new(status: PingStatus, rtt_ms: Option<f64>) -> Self {
        Self { status, rtt_ms }
    }
}

fn measurement(value: &str) -> Option<f64> {
    value
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

#[cfg(target_os = "linux")]
fn executable() -> Option<PathBuf> {
    ["/usr/bin/ping", "/bin/ping"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

#[cfg(target_os = "windows")]
fn executable() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("SystemRoot")?);
    if !root.is_absolute() {
        return None;
    }
    let path = root
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    path.is_file().then_some(path)
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn executable() -> Option<PathBuf> {
    None
}

pub fn available() -> bool {
    executable().is_some()
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux(success: bool, code: Option<i32>, output: &str) -> PingResult {
    if success {
        let rtt = output.lines().find_map(|line| {
            line.split_once("time=")
                .and_then(|(_, value)| value.split_whitespace().next())
                .and_then(measurement)
        });
        // A reply may have a sub-millisecond bound rather than an exact RTT.
        return PingResult::new(PingStatus::Reply, rtt);
    }
    if code == Some(1) {
        PingResult::new(PingStatus::NoReply, None)
    } else {
        PingResult::new(PingStatus::Error, None)
    }
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows(success: bool, output: &str) -> PingResult {
    if !success {
        return PingResult::new(PingStatus::Error, None);
    }
    let value = output.trim();
    if let Some(value) = value.strip_prefix("reply ") {
        return match measurement(value) {
            Some(rtt) => PingResult::new(PingStatus::Reply, Some(rtt)),
            None => PingResult::new(PingStatus::Error, None),
        };
    }
    match value {
        "timeout" => PingResult::new(PingStatus::Timeout, None),
        "unreachable" => PingResult::new(PingStatus::Unreachable, None),
        "no_reply" => PingResult::new(PingStatus::NoReply, None),
        _ => PingResult::new(PingStatus::Error, None),
    }
}

pub async fn probe(
    target: IpAddr,
    timeout_ms: u64,
    cancel: &CancellationToken,
) -> Option<PingResult> {
    if cancel.is_cancelled() {
        return None;
    }
    let Some(path) = executable() else {
        return Some(PingResult::new(PingStatus::Error, None));
    };
    let mut command = Command::new(path);
    command.kill_on_drop(true);
    command.stdin(std::process::Stdio::null());
    #[cfg(target_os = "linux")]
    {
        let timeout = format!("{:.3}", timeout_ms as f64 / 1000.0);
        command
            .env("LC_ALL", "C")
            .args([
                "-n",
                if target.is_ipv4() { "-4" } else { "-6" },
                "-c",
                "1",
                "-W",
            ])
            .arg(timeout)
            .arg(target.to_string());
    }
    #[cfg(target_os = "windows")]
    {
        // Fixed script only; validated literal IP and numeric timeout travel via environment.
        let script = r#"$ErrorActionPreference='Stop'; $p=[System.Net.NetworkInformation.Ping]::new(); try { $r=$p.Send([System.Net.IPAddress]::Parse($env:NETSTUDIO_PING_IP),[int]$env:NETSTUDIO_PING_TIMEOUT); $s=$r.Status.ToString(); if($s -eq 'Success'){Write-Output ('reply '+$r.RoundtripTime.ToString([System.Globalization.CultureInfo]::InvariantCulture))} elseif($s -eq 'TimedOut'){Write-Output 'timeout'} elseif($s -like 'Destination*Unreachable' -or $s -eq 'BadRoute'){Write-Output 'unreachable'} else{Write-Output 'no_reply'} } catch {Write-Output 'error'; exit 1} finally {$p.Dispose()}"#;
        command
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                script,
            ])
            .env("NETSTUDIO_PING_IP", target.to_string())
            .env("NETSTUDIO_PING_TIMEOUT", timeout_ms.to_string());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = target;
        return Some(PingResult::new(PingStatus::Error, None));
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => return None,
            result = tokio::time::timeout(Duration::from_millis(timeout_ms + 5000), command.output()) => result,
        };
        let Ok(Ok(output)) = result else {
            // A failed or stuck process is not evidence of ICMP loss.
            return Some(PingResult::new(PingStatus::Error, None));
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        #[cfg(target_os = "linux")]
        return Some(parse_linux(
            output.status.success(),
            output.status.code(),
            &stdout,
        ));
        #[cfg(target_os = "windows")]
        return Some(parse_windows(output.status.success(), &stdout));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_reply_and_errors() {
        assert_eq!(
            parse_linux(true, Some(0), "64 bytes from 127.0.0.1: time=0.032 ms"),
            PingResult::new(PingStatus::Reply, Some(0.032))
        );
        assert_eq!(
            parse_linux(true, Some(0), "time<1 ms"),
            PingResult::new(PingStatus::Reply, None)
        );
        assert_eq!(parse_linux(false, Some(1), "").status, PingStatus::NoReply);
        assert_eq!(parse_linux(false, Some(2), "").status, PingStatus::Error);
    }

    #[test]
    fn windows_structured_output() {
        assert_eq!(parse_windows(true, "reply 0\r\n").rtt_ms, Some(0.0));
        assert_eq!(parse_windows(true, "timeout").status, PingStatus::Timeout);
        assert_eq!(
            parse_windows(true, "unreachable").status,
            PingStatus::Unreachable
        );
        assert_eq!(parse_windows(true, "reply NaN").status, PingStatus::Error);
        assert_eq!(parse_windows(false, "reply 0").status, PingStatus::Error);
    }

    #[tokio::test]
    async fn pre_cancelled_probe_does_not_start() {
        let token = CancellationToken::new();
        token.cancel();
        assert!(probe("127.0.0.1".parse().unwrap(), 1000, &token)
            .await
            .is_none());
    }

    #[tokio::test]
    #[ignore = "native ICMP smoke requires installed adapter and permitted loopback"]
    async fn native_loopback() {
        assert!(available());
        let result = probe(
            "127.0.0.1".parse().unwrap(),
            1000,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(result.status, PingStatus::Reply);
    }
}
