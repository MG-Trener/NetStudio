//! Explicit resolver queries, no default public DNS or background requests.
use crate::diagnostics::{run_with_env, ReadError};
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, path::PathBuf};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum QueryType {
    A,
    Aaaa,
    Ptr,
}
impl QueryType {
    fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::Aaaa => "AAAA",
            Self::Ptr => "PTR",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub name: String,
    pub server: IpAddr,
    pub record_type: QueryType,
    pub authorized: bool,
}

pub fn query_name(value: &str, kind: QueryType) -> Option<String> {
    if value.len() > 254 {
        return None;
    }
    let value = value.trim();
    if matches!(kind, QueryType::Ptr) {
        return match value.parse::<IpAddr>().ok()? {
            IpAddr::V4(ip) => {
                let [a, b, c, d] = ip.octets();
                Some(format!("{d}.{c}.{b}.{a}.in-addr.arpa."))
            }
            IpAddr::V6(ip) => {
                let hex = format!("{:032x}", u128::from(ip));
                let reversed = hex
                    .chars()
                    .rev()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(".");
                Some(format!("{reversed}.ip6.arpa."))
            }
        };
    }
    let name = value.strip_suffix('.').unwrap_or(value);
    if name.is_empty()
        || name.len() > 253
        || !name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return None;
    }
    Some(format!("{}.", name.to_ascii_lowercase()))
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    pub ttl: u32,
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Answer {
    pub status: String,
    pub records: Vec<Record>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub query: String,
    pub server: String,
    pub source: &'static str,
    pub status: String,
    pub records: Vec<Record>,
    pub truncated: bool,
}

#[cfg(any(target_os = "linux", test))]
fn parse_dig(raw: &str) -> Result<Answer, ReadError> {
    let status = raw
        .lines()
        .find_map(|line| {
            line.strip_prefix(";; ->>HEADER<<-")
                .and_then(|line| line.split_once("status: "))
                .and_then(|(_, rest)| rest.split_once(','))
                .map(|(status, _)| status.to_owned())
        })
        .ok_or(ReadError::InvalidOutput)?;
    let mut records = Vec::new();
    for line in raw
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with(';'))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() != 5 || fields[2] != "IN" {
            continue;
        }
        if !matches!(fields[3], "A" | "AAAA" | "PTR" | "CNAME") {
            continue;
        }
        let ttl = fields[1].parse().map_err(|_| ReadError::InvalidOutput)?;
        records.push(Record {
            name: fields[0].into(),
            ttl,
            kind: fields[3].into(),
            value: fields[4].into(),
        });
    }
    Ok(Answer { status, records })
}

#[cfg(target_os = "linux")]
async fn execute(
    name: &str,
    server: IpAddr,
    kind: QueryType,
) -> Result<(&'static str, Answer), ReadError> {
    let path = ["/usr/bin/dig", "/bin/dig"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .ok_or(ReadError::Unsupported)?;
    let resolver = format!("@{server}");
    let raw = run_with_env(
        path,
        &[
            "-r",
            &resolver,
            "-q",
            name,
            "-t",
            kind.name(),
            "+nosearch",
            "+noall",
            "+comments",
            "+answer",
            "+time=3",
            "+tries=1",
        ],
        &[],
    )
    .await?;
    Ok(("dig", parse_dig(&raw)?))
}

#[cfg(target_os = "windows")]
async fn execute(
    name: &str,
    server: IpAddr,
    kind: QueryType,
) -> Result<(&'static str, Answer), ReadError> {
    let root = PathBuf::from(std::env::var_os("SystemRoot").ok_or(ReadError::Unsupported)?);
    if !root.is_absolute() {
        return Err(ReadError::Unsupported);
    }
    let path = root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if !path.is_file() {
        return Err(ReadError::Unsupported);
    }
    let script = r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); $status='NOERROR'; $rows=@(); try { $rows=@(Resolve-DnsName -Name $env:NETSTUDIO_DNS_NAME -Server $env:NETSTUDIO_DNS_SERVER -Type $env:NETSTUDIO_DNS_TYPE -DnsOnly -NoHostsFile -ErrorAction Stop | Where-Object {$_.Section.ToString() -eq 'Answer' -and $_.Type.ToString() -in @('A','AAAA','PTR','CNAME')} | ForEach-Object {$t=$_.Type.ToString(); [pscustomobject]@{name=[string]$_.Name;ttl=[uint32]$_.TTL;kind=$t;value=if($t -in @('A','AAAA')){[string]$_.IPAddress}else{[string]$_.NameHost}}}) } catch { $id=$_.FullyQualifiedErrorId; $status=if($id -like 'DNS_ERROR_RCODE_NAME_ERROR*'){'NXDOMAIN'}elseif($id -like 'DNS_INFO_NO_RECORDS*'){'NODATA'}elseif($id -like 'DNS_ERROR_RCODE_SERVER_FAILURE*'){'SERVFAIL'}elseif($id -like 'DNS_ERROR_RCODE_REFUSED*'){'REFUSED'}else{'QUERY_FAILED'} }; ConvertTo-Json -InputObject ([pscustomobject]@{status=$status;records=@($rows)}) -Depth 5 -Compress"#;
    let server = server.to_string();
    let raw = run_with_env(
        path,
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ],
        &[
            ("NETSTUDIO_DNS_NAME", name),
            ("NETSTUDIO_DNS_SERVER", &server),
            ("NETSTUDIO_DNS_TYPE", kind.name()),
        ],
    )
    .await?;
    let answer = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|_| ReadError::InvalidOutput)?;
    Ok(("Resolve-DnsName", answer))
}

pub async fn lookup(request: Request, name: String) -> Result<Response, ReadError> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let (source, mut answer) = execute(&name, request.server, request.record_type).await?;
        let truncated = answer.records.len() > 256;
        let requested = request.record_type.name();
        if answer.status == "NOERROR" && !answer.records.iter().any(|row| row.kind == requested) {
            answer.status = "NODATA".into();
        }
        answer.records.truncate(256);
        Ok(Response {
            query: name,
            server: request.server.to_string(),
            source,
            status: answer.status,
            records: answer.records,
            truncated,
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (request, name);
        Err(ReadError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_reverse() {
        assert_eq!(
            query_name("HOST.example", QueryType::A).as_deref(),
            Some("host.example.")
        );
        assert_eq!(
            query_name("192.0.2.5", QueryType::Ptr).as_deref(),
            Some("5.2.0.192.in-addr.arpa.")
        );
        let reverse = query_name("::1", QueryType::Ptr).unwrap();
        assert!(reverse.starts_with("1.0.0."));
        assert!(reverse.ends_with(".ip6.arpa."));
        assert_eq!(reverse.trim_end_matches('.').split('.').count(), 34);
        for value in [
            "-x.example",
            "@8.8.8.8",
            "a..b",
            "a;whoami",
            "a b",
            "a.example..",
        ] {
            assert!(query_name(value, QueryType::A).is_none());
        }
    }

    #[test]
    fn parses_real_record_types_and_empty_answer() {
        let answer = parse_dig(";; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: 12\nexample.test. 120 IN A 192.0.2.1\n").unwrap();
        assert_eq!(answer.status, "NOERROR");
        assert_eq!(answer.records[0].ttl, 120);
        assert_eq!(answer.records[0].value, "192.0.2.1");
        let missing =
            parse_dig(";; ->>HEADER<<- opcode: QUERY, status: NXDOMAIN, id: 13\n").unwrap();
        assert_eq!(missing.status, "NXDOMAIN");
        assert!(missing.records.is_empty());
        assert!(parse_dig("garbage").is_err());
    }
}
