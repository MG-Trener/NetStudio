pub mod capture;
pub mod capture_plan;
pub mod lab_protocol;
pub mod network_transaction;
pub mod rdap;
pub mod whois;
pub mod subnet;
pub mod tcp_stream;

use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Debug, Serialize)]
pub struct ErrorDto {
    pub code: &'static str,
    pub message: &'static str,
    pub retryable: bool,
}
impl ErrorDto {
    pub const fn validation(message: &'static str) -> Self {
        Self {
            code: "validation",
            message,
            retryable: false,
        }
    }
    pub const fn storage() -> Self {
        Self {
            code: "storage",
            message: "Local storage operation failed",
            retryable: true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct IpCalculation {
    pub family: u8,
    pub prefix: u8,
    pub network: String,
    pub netmask: Option<String>,
    pub broadcast: Option<String>,
    pub first: String,
    pub last: String,
    pub address_count: String,
    pub usable_count: Option<String>,
}

pub fn calculate(input: &str) -> Result<IpCalculation, ErrorDto> {
    let (ip, prefix) = input
        .trim()
        .split_once('/')
        .ok_or(ErrorDto::validation("Expected IP/prefix"))?;
    let ip: IpAddr = ip
        .parse()
        .map_err(|_| ErrorDto::validation("Invalid IP address"))?;
    let prefix: u8 = match ip {
        IpAddr::V4(_) if prefix.contains('.') => {
            let mask = u32::from(
                prefix
                    .parse::<Ipv4Addr>()
                    .map_err(|_| ErrorDto::validation("Invalid IPv4 mask"))?,
            );
            let ones = mask.leading_ones() as u8;
            let expected = if ones == 0 {
                0
            } else {
                u32::MAX << (32 - ones)
            };
            if mask != expected {
                return Err(ErrorDto::validation("Non-contiguous IPv4 mask"));
            }
            ones
        }
        _ => prefix
            .parse()
            .map_err(|_| ErrorDto::validation("Invalid prefix"))?,
    };
    match ip {
        IpAddr::V4(ip) if prefix <= 32 => {
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - prefix)
            };
            let start = u32::from(ip) & mask;
            let end = start | !mask;
            let count = 1u64 << (32 - prefix);
            let (first, last, usable) = if prefix < 31 {
                (start + 1, end - 1, count - 2)
            } else {
                (start, end, count)
            };
            Ok(IpCalculation {
                family: 4,
                prefix,
                network: Ipv4Addr::from(start).to_string(),
                netmask: Some(Ipv4Addr::from(mask).to_string()),
                broadcast: if prefix < 31 {
                    Some(Ipv4Addr::from(end).to_string())
                } else {
                    None
                },
                first: Ipv4Addr::from(first).to_string(),
                last: Ipv4Addr::from(last).to_string(),
                address_count: count.to_string(),
                usable_count: Some(usable.to_string()),
            })
        }
        IpAddr::V6(ip) if prefix <= 128 => {
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - prefix)
            };
            let start = u128::from(ip) & mask;
            let end = start | !mask;
            let count = if prefix == 0 {
                "340282366920938463463374607431768211456".to_owned()
            } else {
                (1u128 << (128 - prefix)).to_string()
            };
            Ok(IpCalculation {
                family: 6,
                prefix,
                network: Ipv6Addr::from(start).to_string(),
                netmask: None,
                broadcast: None,
                first: Ipv6Addr::from(start).to_string(),
                last: Ipv6Addr::from(end).to_string(),
                address_count: count,
                usable_count: None,
            })
        }
        _ => Err(ErrorDto::validation("Prefix outside address family bounds")),
    }
}

pub const MAX_SCAN_ENDPOINTS: usize = 65535;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScanMode {
    Gentle,
    #[default]
    Standard,
    Fast,
}
impl ScanMode {
    pub fn parallelism(self) -> usize {
        match self {
            Self::Gentle => 8,
            Self::Standard => 32,
            Self::Fast => 64,
        }
    }
    pub fn launch_interval_ms(self) -> u64 {
        match self {
            Self::Gentle => 50,
            Self::Standard => 10,
            Self::Fast => 5,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScanRequest {
    pub hosts: Vec<IpAddr>,
    pub ports: Vec<u16>,
    pub timeout_ms: u64,
    #[serde(default)]
    pub mode: ScanMode,
    pub authorized: bool,
}
impl ScanRequest {
    pub fn validate(&self) -> Result<Vec<std::net::SocketAddr>, ErrorDto> {
        if !self.authorized {
            return Err(ErrorDto::validation(
                "Confirm authorization for the selected targets",
            ));
        }
        if self.hosts.is_empty()
            || self.hosts.len() > 256
            || self.ports.is_empty()
            || self.ports.len() > MAX_SCAN_ENDPOINTS
            || self.hosts.len().saturating_mul(self.ports.len()) > MAX_SCAN_ENDPOINTS
            || self.ports.contains(&0)
            || !(500..=5000).contains(&self.timeout_ms)
        {
            return Err(ErrorDto::validation(
                "Expected 1–65535 endpoints, nonzero ports and 500–5000 ms timeout",
            ));
        }
        if self.hosts.iter().any(|ip| {
            ip.is_unspecified()
                || ip.is_multicast()
                || matches!(ip, IpAddr::V4(v) if v.is_broadcast())
        }) {
            return Err(ErrorDto::validation("Use unicast destination addresses"));
        }
        let mut endpoints = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for host in &self.hosts {
            for port in &self.ports {
                let endpoint = std::net::SocketAddr::new(*host, *port);
                if seen.insert(endpoint) {
                    endpoints.push(endpoint);
                }
            }
        }
        Ok(endpoints)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ipv4_edges() {
        let a = calculate("192.168.50.106/255.255.255.0").unwrap();
        assert_eq!(a.network, "192.168.50.0");
        assert_eq!(a.broadcast.as_deref(), Some("192.168.50.255"));
        assert_eq!(a.usable_count.as_deref(), Some("254"));
        assert_eq!(
            calculate("192.0.2.1/31").unwrap().usable_count.as_deref(),
            Some("2")
        );
        assert_eq!(calculate("192.0.2.1/32").unwrap().first, "192.0.2.1");
        assert_eq!(calculate("0.0.0.0/0").unwrap().address_count, "4294967296");
    }
    #[test]
    fn ipv6_edges() {
        assert_eq!(
            calculate("::/0").unwrap().address_count,
            "340282366920938463463374607431768211456"
        );
        let a = calculate("2001:db8::1/127").unwrap();
        assert_eq!(a.network, "2001:db8::");
        assert_eq!(a.address_count, "2");
        assert!(a.broadcast.is_none());
        assert_eq!(calculate("::1/128").unwrap().address_count, "1");
    }
    #[test]
    fn invalid_input() {
        for value in [
            "192.0.2.1/33",
            "::1/129",
            "1.2.3.4/255.0.255.0",
            "bad/24",
            "1.2.3.4",
        ] {
            assert!(calculate(value).is_err());
        }
    }
    #[test]
    fn scan_bounds_and_permission() {
        let mut request = ScanRequest {
            hosts: vec!["127.0.0.1".parse().unwrap()],
            ports: vec![22, 22],
            timeout_ms: 1000,
            mode: ScanMode::Standard,
            authorized: false,
        };
        assert!(request.validate().is_err());
        request.authorized = true;
        assert_eq!(request.validate().unwrap().len(), 1);
        request.ports = (1..=u16::MAX).collect();
        assert_eq!(request.validate().unwrap().len(), MAX_SCAN_ENDPOINTS);
        request.hosts.push("127.0.0.2".parse().unwrap());
        assert!(request.validate().is_err());
        request.hosts.pop();
        request.ports = vec![22];
        request.ports.push(0);
        assert!(request.validate().is_err());
    }
}
