use std::net::IpAddr;

#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Ip(IpAddr),
    Domain(String),
}

impl Target {
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if input.len() > 254 {
            return None;
        }
        if let Ok(ip) = input.parse() {
            return Some(Self::Ip(ip));
        }
        let name = input.strip_suffix('.').unwrap_or(input);
        if name.len() > 253
            || !name.contains('.')
            || !name.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
            || !name
                .rsplit('.')
                .next()?
                .bytes()
                .any(|c| c.is_ascii_alphabetic())
        {
            return None;
        }
        Some(Self::Domain(name.to_ascii_lowercase()))
    }

    pub fn key(&self) -> String {
        match self {
            Self::Ip(ip) => ip.to_string(),
            Self::Domain(name) => name.clone(),
        }
    }

    pub fn registry(&self) -> &'static str {
        match self {
            Self::Ip(IpAddr::V4(_)) => "ipv4",
            Self::Ip(IpAddr::V6(_)) => "ipv6",
            Self::Domain(_) => "dns",
        }
    }

    pub fn local_only(&self) -> bool {
        match self {
            Self::Ip(ip) => {
                let ranges: &[&str] = if ip.is_ipv4() {
                    &[
                        "0.0.0.0/8",
                        "10.0.0.0/8",
                        "100.64.0.0/10",
                        "127.0.0.0/8",
                        "169.254.0.0/16",
                        "172.16.0.0/12",
                        "192.0.0.0/24",
                        "192.0.2.0/24",
                        "192.88.99.0/24",
                        "192.168.0.0/16",
                        "198.18.0.0/15",
                        "198.51.100.0/24",
                        "203.0.113.0/24",
                        "224.0.0.0/3",
                    ]
                } else {
                    &["2001::/23", "2001:db8::/32", "2002::/16", "3fff::/20"]
                };
                let text = ip.to_string();
                // Conservative policy: only ordinary IPv6 global-unicast space is eligible.
                (ip.is_ipv6() && !crate::subnet::contains("2000::/3", &text).unwrap_or(false))
                    || ranges
                        .iter()
                        .any(|range| crate::subnet::contains(range, &text).unwrap_or(false))
            }
            Self::Domain(name) => [
                "local",
                "localhost",
                "test",
                "invalid",
                "example",
                "internal",
                "onion",
                "home.arpa",
                "example.com",
                "example.net",
                "example.org",
            ]
            .iter()
            .any(|suffix| name.as_str() == *suffix || name.ends_with(&format!(".{suffix}"))),
        }
    }

    pub fn match_length(&self, entry: &str) -> Option<usize> {
        match self {
            Self::Ip(ip) => {
                let (_, prefix) = entry.split_once('/')?;
                if crate::subnet::contains(entry, &ip.to_string()).ok()? {
                    prefix.parse().ok()
                } else {
                    None
                }
            }
            Self::Domain(name) => {
                let entry = entry.trim_end_matches('.').to_ascii_lowercase();
                if !entry.is_empty() && (name == &entry || name.ends_with(&format!(".{entry}"))) {
                    Some(entry.split('.').count())
                } else {
                    None
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_targets_never_need_network() {
        for value in [
            "192.168.50.3",
            "100.64.0.1",
            "127.0.0.1",
            "::1",
            "fc00::1",
            "::ffff:8.8.8.8",
            "2001:db8::1",
            "server.local",
            "host.home.arpa",
            "example.org",
        ] {
            assert!(Target::parse(value).unwrap().local_only(), "{value}");
        }
        assert!(!Target::parse("8.8.8.8").unwrap().local_only());
        assert!(!Target::parse("2606:4700::1").unwrap().local_only());
    }

    #[test]
    fn normalized_and_bounded_input() {
        assert_eq!(Target::parse(" HOST.COM. ").unwrap().key(), "host.com");
        for value in [
            "https://host.com",
            "host.com/path",
            "host..com",
            "host",
            "999.1.1.1",
            "-host.com",
        ] {
            assert!(Target::parse(value).is_none(), "{value}");
        }
        assert_eq!(
            Target::parse("a.b.com").unwrap().match_length("b.com"),
            Some(2)
        );
        assert_eq!(
            Target::parse("notcom.net").unwrap().match_length("com"),
            None
        );
        assert_eq!(
            Target::parse("8.8.8.8").unwrap().match_length("8.0.0.0/8"),
            Some(8)
        );
    }
}
