use super::{error, with_remote, RemoteState};
use netstudio_core::ErrorDto;
use serde::Serialize;
use ssh2::{ExtendedData, Session};
use std::{
    io::Read,
    time::{Duration, Instant},
};
use tauri::State;

const MAX_OUTPUT: usize = 64 * 1024;
const DEADLINE: Duration = Duration::from_secs(18);
// Fixed script only. No client input, sudo, shell interpolation of file contents,
// configuration writes, process arguments, listening on sockets or agent install.
// Each optional command is bounded by timeout; stdout sections are data only.
const COMMAND: &str = r#"PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C timeout 14s /bin/sh -c '
export PATH LC_ALL
printf "%s\n" "@NETSTUDIO:os"
grep "^PRETTY_NAME=" /etc/os-release 2>/dev/null | head -n 1
printf "%s\n" "@NETSTUDIO:kernel"
uname -r 2>/dev/null
printf "%s\n" "@NETSTUDIO:uptime"
cat /proc/uptime 2>/dev/null
printf "%s\n" "@NETSTUDIO:cpu"
head -n 1 /proc/stat 2>/dev/null
printf "%s\n" "@NETSTUDIO:load"
cat /proc/loadavg 2>/dev/null
printf "%s\n" "@NETSTUDIO:memory"
grep -E "^(MemTotal|MemAvailable|SwapTotal|SwapFree):" /proc/meminfo 2>/dev/null
printf "%s\n" "@NETSTUDIO:disk"
timeout 3s df -Pk -l -x tmpfs -x devtmpfs 2>/dev/null | head -n 65
printf "%s\n" "@NETSTUDIO:interfaces"
timeout 3s ip -brief address show 2>/dev/null | head -n 65
printf "%s\n" "@NETSTUDIO:ports"
timeout 3s ss -H -lntu 2>/dev/null | head -n 101
printf "%s\n" "@NETSTUDIO:processes"
timeout 3s ps -eo pid,pcpu,pmem,comm --sort=-pcpu 2>/dev/null | head -n 21
printf "%s\n" "@NETSTUDIO:end"
'"#;

#[derive(Serialize, Debug, PartialEq, Eq)]
struct Cpu {
    total: u64,
    idle: u64,
}
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Memory {
    total_kib: u64,
    available_kib: u64,
    swap_total_kib: u64,
    swap_free_kib: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    os: Option<String>,
    kernel: Option<String>,
    uptime_seconds: Option<f64>,
    cpu: Option<Cpu>,
    load: Option<[f64; 3]>,
    memory: Option<Memory>,
    disks: Vec<String>,
    interfaces: Vec<String>,
    ports: Vec<String>,
    processes: Vec<String>,
}
const SECTIONS: [&str; 11] = [
    "os",
    "kernel",
    "uptime",
    "cpu",
    "load",
    "memory",
    "disk",
    "interfaces",
    "ports",
    "processes",
    "end",
];

fn cpu(line: &str) -> Option<Cpu> {
    let mut fields = line.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    // user, nice, system, idle, iowait, irq, softirq, steal.
    // guest counters are already included in user/nice.
    let values: Vec<u64> = fields
        .take(8)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    if values.len() < 8 {
        return None;
    }
    let total = values
        .iter()
        .try_fold(0u64, |sum, &value| sum.checked_add(value))?;
    let idle = values[3].checked_add(values[4])?;
    Some(Cpu { total, idle })
}
fn memory(lines: &[&str]) -> Option<Memory> {
    fn value(lines: &[&str], key: &str) -> Option<u64> {
        let line = lines.iter().find_map(|line| line.strip_prefix(key))?;
        let mut parts = line.split_whitespace();
        let number = parts.next()?.parse().ok()?;
        if parts.next()? != "kB" {
            return None;
        }
        Some(number)
    }
    let total_kib = value(lines, "MemTotal:")?;
    let available_kib = value(lines, "MemAvailable:")?;
    let swap_total_kib = value(lines, "SwapTotal:")?;
    let swap_free_kib = value(lines, "SwapFree:")?;
    if total_kib == 0 || available_kib > total_kib || swap_free_kib > swap_total_kib {
        return None;
    }
    Some(Memory {
        total_kib,
        available_kib,
        swap_total_kib,
        swap_free_kib,
    })
}
fn number(raw: &str) -> Option<f64> {
    let value: f64 = raw.parse().ok()?;
    (value.is_finite() && value >= 0.0).then_some(value)
}
fn clean(line: &str) -> String {
    line.chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .take(1024)
        .collect()
}
fn rows(lines: &[&str], limit: usize) -> Vec<String> {
    lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .take(limit)
        .map(|line| clean(line))
        .collect()
}
fn parse(raw: &[u8]) -> Result<Snapshot, ErrorDto> {
    let text = String::from_utf8_lossy(raw);
    let mut sections: Vec<Vec<&str>> = (0..SECTIONS.len()).map(|_| Vec::new()).collect();
    let mut next = 0usize;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("@NETSTUDIO:") {
            if SECTIONS.get(next).copied() != Some(name) {
                return Err(error("invalid_output", "Unexpected monitor section"));
            }
            next += 1;
        } else if next > 0 && next < SECTIONS.len() {
            sections[next - 1].push(line);
        }
    }
    if next != SECTIONS.len() {
        return Err(error("invalid_output", "Incomplete monitor response"));
    }
    let first = |index: usize| sections[index].first().copied().unwrap_or("");
    let os = first(0)
        .strip_prefix("PRETTY_NAME=")
        .map(|value| clean(value.trim_matches('"')))
        .filter(|s| !s.is_empty());
    let kernel = Some(clean(first(1))).filter(|s| !s.is_empty());
    let uptime_seconds = first(2).split_whitespace().next().and_then(number);
    let mut load_fields = first(4).split_whitespace();
    let load = (|| {
        Some([
            number(load_fields.next()?)?,
            number(load_fields.next()?)?,
            number(load_fields.next()?)?,
        ])
    })();
    Ok(Snapshot {
        os,
        kernel,
        uptime_seconds,
        cpu: cpu(first(3)),
        load,
        memory: memory(&sections[5]),
        disks: rows(&sections[6], 65),
        interfaces: rows(&sections[7], 65),
        ports: rows(&sections[8], 101),
        processes: rows(&sections[9], 21),
    })
}

fn collect(session: &Session) -> Result<Snapshot, ErrorDto> {
    let start = Instant::now();
    let mut channel = session
        .channel_session()
        .map_err(|_| error("ssh", "Cannot open monitor channel"))?;
    channel
        .handle_extended_data(ExtendedData::Ignore)
        .map_err(|_| error("ssh", "Cannot configure monitor streams"))?;
    channel
        .exec(COMMAND)
        .map_err(|_| error("ssh", "Server refused monitoring command"))?;
    let mut data = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        if start.elapsed() >= DEADLINE {
            return Err(error("timeout", "Monitoring deadline exceeded"));
        }
        let n = channel
            .read(&mut buffer)
            .map_err(|_| error("ssh", "Monitor output read failed"))?;
        if n == 0 {
            break;
        }
        if data.len() + n > MAX_OUTPUT {
            return Err(error("output_limit", "Monitor output exceeds 64 KiB"));
        }
        data.extend_from_slice(&buffer[..n]);
    }
    if !channel.eof() {
        return Err(error("invalid_output", "Monitoring output interrupted"));
    }
    channel
        .wait_close()
        .map_err(|_| error("ssh", "Monitor channel closure not confirmed"))?;
    if channel
        .exit_status()
        .map_err(|_| error("ssh", "Monitor exit status unavailable"))?
        != 0
    {
        return Err(error("ssh", "Monitoring command did not complete"));
    }
    if start.elapsed() >= DEADLINE {
        return Err(error("timeout", "Monitoring deadline exceeded"));
    }
    parse(&data)
}

#[tauri::command]
pub async fn remote_monitor_snapshot(
    connection_id: String,
    state: State<'_, RemoteState>,
) -> Result<Snapshot, ErrorDto> {
    with_remote(state.inner().clone(), connection_id, |connection| {
        let connection = connection
            .as_ref()
            .ok_or_else(|| error("disconnected", "Connect first"))?;
        // Use the file transport lock; never contend with the independent PTY.
        collect(&connection._session)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_cpu_without_double_counting_guest_and_checks_overflow() {
        assert_eq!(
            cpu("cpu 10 2 3 40 5 1 2 3 9 1"),
            Some(Cpu {
                total: 66,
                idle: 45
            })
        );
        assert!(cpu("cpu 1 2").is_none());
        assert!(cpu("cpu 18446744073709551615 1 0 0 0 0 0 0").is_none());
    }
    #[test]
    fn parses_memory_and_refuses_impossible_values() {
        let lines = [
            "MemTotal: 100 kB",
            "MemAvailable: 40 kB",
            "SwapTotal: 50 kB",
            "SwapFree: 20 kB",
        ];
        assert_eq!(
            memory(&lines),
            Some(Memory {
                total_kib: 100,
                available_kib: 40,
                swap_total_kib: 50,
                swap_free_kib: 20
            })
        );
        assert!(memory(&[
            "MemTotal: 100 kB",
            "MemAvailable: 120 kB",
            "SwapTotal: 0 kB",
            "SwapFree: 0 kB"
        ])
        .is_none());
    }
    #[test]
    fn section_order_and_missing_values() {
        let fixture = SECTIONS
            .iter()
            .map(|name| format!("@NETSTUDIO:{name}\n"))
            .collect::<String>();
        let snapshot = parse(fixture.as_bytes()).unwrap();
        assert!(snapshot.cpu.is_none() && snapshot.memory.is_none() && snapshot.ports.is_empty());
        assert!(parse(b"@NETSTUDIO:cpu\n").is_err());
        assert!(number("NaN").is_none());
    }
}
