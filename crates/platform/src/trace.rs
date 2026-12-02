use serde::Serialize;
use std::{net::IpAddr, path::PathBuf, time::Duration};
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Serialize)]
pub struct Hop {
    pub number: u8,
    pub addresses: Vec<String>,
    pub timings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Trace {
    pub source: &'static str,
    pub state: &'static str,
    pub reached: bool,
    pub hops: Vec<Hop>,
}

fn timing_token(field: &str) -> Option<String> {
    let number = field.strip_prefix('<').unwrap_or(field);
    let normalized = number.replace(',', ".");
    if normalized.is_empty()
        || !normalized.bytes().all(|c| c.is_ascii_digit() || c == b'.')
        || !normalized.parse::<f64>().ok()?.is_finite()
    {
        return None;
    }
    Some(if field.starts_with('<') {
        format!("<{normalized}")
    } else {
        normalized
    })
}

fn parse_hops(raw: &str, limit: u8) -> Vec<Hop> {
    let mut hops = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        let mut fields = line.split_whitespace();
        let Some(number) = fields.next().and_then(|s| s.parse::<u8>().ok()) else {
            continue;
        };
        if number == 0 || number > limit || hops.last().is_some_and(|h: &Hop| h.number >= number) {
            continue;
        }
        let mut addresses = Vec::new();
        let mut timings = Vec::new();
        let mut pending_time = None;
        for field in fields {
            let field = field.trim_matches(['[', ']', '(', ')', ',']);
            if let Ok(ip) = field.parse::<IpAddr>() {
                let address = ip.to_string();
                if !addresses.contains(&address) {
                    addresses.push(address);
                }
                pending_time = None;
            } else if field == "*" {
                timings.push("*".to_string());
                pending_time = None;
            } else if field == "ms" || field == "мс" || field == "�" || field == "��" {
                if let Some(value) = pending_time.take() {
                    timings.push(value);
                }
            } else if let Some(value) = timing_token(field) {
                pending_time = Some(value);
            } else {
                // Legacy Windows code pages may corrupt the localized time unit.
                // Accept only a numeric token immediately followed by a short
                // non-ASCII token, never localized status/prose.
                if field.len() <= 12 && !field.is_ascii() {
                    if let Some(value) = pending_time.take() {
                        timings.push(value);
                    }
                }
                pending_time = None;
            }
        }
        hops.push(Hop {
            number,
            addresses,
            timings,
        });
    }
    hops
}

#[cfg(target_os = "windows")]
fn executable() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("SystemRoot")?);
    if !root.is_absolute() {
        return None;
    }
    let path = root.join("System32").join("tracert.exe");
    path.is_file().then_some(path)
}

#[cfg(target_os = "linux")]
fn executable() -> Option<PathBuf> {
    [
        "/usr/bin/traceroute",
        "/usr/sbin/traceroute",
        "/bin/traceroute",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|path| path.is_file())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn executable() -> Option<PathBuf> {
    None
}

pub fn available() -> bool {
    executable().is_some()
}

pub async fn run(target: IpAddr, limit: u8, cancel: &CancellationToken) -> Trace {
    let source = if cfg!(windows) {
        "tracert (ICMP)"
    } else {
        "traceroute (UDP)"
    };
    let mut result = Trace {
        source,
        state: "failed",
        reached: false,
        hops: Vec::new(),
    };
    if cancel.is_cancelled() {
        result.state = "cancelled";
        return result;
    }
    let Some(path) = executable() else {
        result.state = "unsupported";
        return result;
    };
    let mut command = crate::process::system_command(path);
    let family = if target.is_ipv4() { "-4" } else { "-6" };
    let hops = limit.to_string();
    let target_text = target.to_string();
    #[cfg(target_os = "windows")]
    command.args(["-d", family, "-h", &hops, "-w", "1000", &target_text]);
    #[cfg(target_os = "linux")]
    command.env("LC_ALL", "C").args([
        "-n",
        family,
        "-m",
        &hops,
        "-q",
        "1",
        "-w",
        "1",
        &target_text,
    ]);
    command
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return result;
    };
    let Some(stdout) = child.stdout.take() else {
        return result;
    };
    let output = async {
        let mut bytes = Vec::new();
        stdout.take(65537).read_to_end(&mut bytes).await?;
        if bytes.len() > 65536 {
            return Err(std::io::Error::other("output limit"));
        }
        let status = child.wait().await?;
        Ok::<_, std::io::Error>((status.success(), bytes))
    };
    let completed = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            result.state = "cancelled";
            return result;
        }
        value = tokio::time::timeout(Duration::from_secs(75), output) => value,
    };
    let (success, bytes) = match completed {
        Ok(Ok(value)) => value,
        Ok(Err(_)) => return result,
        Err(_) => {
            result.state = "timeout";
            return result;
        }
    };
    result.hops = parse_hops(&String::from_utf8_lossy(&bytes), limit);
    result.reached = result
        .hops
        .iter()
        .any(|hop| hop.addresses.contains(&target_text));
    result.state = if success { "completed" } else { "failed" };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_rows_ignore_localized_headers_and_timeouts() {
        let rows = parse_hops("Трассировка\n 1 <1 ms 1 ms 1 ms 192.0.2.1\n 2 * * * Превышен интервал\n 3 2001:db8::1 1.2 ms\n", 3);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].addresses, ["192.0.2.1"]);
        assert_eq!(rows[0].timings, ["<1", "1", "1"]);
        assert!(rows[1].addresses.is_empty());
        assert_eq!(rows[1].timings, ["*", "*", "*"]);
        assert_eq!(rows[2].addresses, ["2001:db8::1"]);
        assert_eq!(rows[2].timings, ["1.2"]);
    }

    #[test]
    fn legacy_console_text_does_not_leak_into_hops() {
        let rows = parse_hops(" 1 <1 �� 2 ms * 192.0.2.1 �текст\n 2 * * 192.0.2.2 ����", 2);
        assert_eq!(rows[0].timings, ["<1", "2", "*"]);
        assert_eq!(rows[1].addresses, ["192.0.2.2"]);
        assert_eq!(rows[1].timings, ["*", "*"]);
    }

    #[tokio::test]
    async fn pre_cancelled_trace() {
        let token = CancellationToken::new();
        token.cancel();
        let result = run("127.0.0.1".parse().unwrap(), 3, &token).await;
        assert_eq!(result.state, "cancelled");
    }

    #[tokio::test]
    #[ignore = "native traceroute requires installed OS adapter"]
    async fn native_trace_loopback() {
        assert!(available());
        let result = run("127.0.0.1".parse().unwrap(), 3, &CancellationToken::new()).await;
        assert_eq!(result.state, "completed");
        assert!(result.reached);
    }
}
