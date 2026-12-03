//! Bounded classic WHOIS parsing. Never persist raw registry responses,
//! contact fields or arbitrary referral destinations.
use crate::rdap::Target;
use serde::{Deserialize, Serialize};

pub const MAX_RESPONSE: usize = 256 * 1024;
pub const IANA: &str = "whois.iana.org";
const SERVERS: &[&str] = &[
    "whois.arin.net",
    "whois.ripe.net",
    "whois.apnic.net",
    "whois.lacnic.net",
    "whois.afrinic.net",
    "whois.verisign-grs.com",
    "whois.nic.kz",
    "whois.pir.org",
    "whois.nic.uk",
    "whois.denic.de",
    "whois.nic.fr",
];

pub fn referral(raw: &str) -> Option<&'static str> {
    let mut values = raw.lines().filter_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.trim().eq_ignore_ascii_case("refer") || k.trim().eq_ignore_ascii_case("whois") {
            Some(v.trim().trim_end_matches('.'))
        } else {
            None
        }
    });
    let first = values.next()?;
    if values.any(|v| !v.eq_ignore_ascii_case(first)) {
        return None;
    }
    SERVERS
        .iter()
        .copied()
        .find(|s| s.eq_ignore_ascii_case(first))
}
pub fn query(target: &Target, server: &str) -> String {
    // IANA domain registry is authoritative only for the TLD.
    let key = target.key();
    let value = if server == IANA {
        match target {
            Target::Domain(_) => key.rsplit('.').next().unwrap_or(&key).to_owned(),
            _ => key,
        }
    } else {
        key
    };
    if server == "whois.arin.net" && matches!(target, Target::Ip(_)) {
        format!("n + {value}\r\n")
    } else {
        format!("{value}\r\n")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Summary {
    pub domain: Option<String>,
    pub network: Option<String>,
    pub handle: Option<String>,
    pub country: Option<String>,
    pub registration: Option<String>,
    pub expiration: Option<String>,
    pub last_changed: Option<String>,
    pub nameservers: Vec<String>,
    pub status: Vec<String>,
}
fn field(v: &str) -> Option<String> {
    let v: String = v
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect();
    if v.is_empty() || v.contains('@') || v.contains("://") {
        None
    } else {
        Some(v)
    }
}
fn set(slot: &mut Option<String>, v: &str) {
    if slot.is_none() {
        *slot = field(v);
    }
}
fn add(slot: &mut Vec<String>, v: &str) {
    if slot.len() < 32 {
        if let Some(v) = field(v) {
            if !slot.contains(&v) {
                slot.push(v);
            }
        }
    }
}
pub fn summarize(raw: &str) -> Option<Summary> {
    if raw.len() > MAX_RESPONSE {
        return None;
    }
    let mut s = Summary::default();
    for line in raw.lines() {
        if line.starts_with(['%', '#', '>']) {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        match k.trim().to_ascii_lowercase().as_str() {
            "domain name" | "domain" => set(&mut s.domain, v),
            "netrange" | "inetnum" | "inet6num" | "cidr" => set(&mut s.network, v),
            "nethandle" | "netname" | "handle" => set(&mut s.handle, v),
            "country" => {
                let v = v.trim();
                if v.len() == 2 && v.bytes().all(|b| b.is_ascii_alphabetic()) {
                    set(&mut s.country, v);
                }
            }
            "creation date" | "created" | "regdate" => set(&mut s.registration, v),
            "registry expiry date" | "expiration date" | "paid-till" => set(&mut s.expiration, v),
            "updated date" | "last-modified" | "changed" => set(&mut s.last_changed, v),
            "name server" | "nserver" => {
                if let Some(name) = v.split_whitespace().next() {
                    if matches!(Target::parse(name), Some(Target::Domain(_))) {
                        add(&mut s.nameservers, name);
                    }
                }
            }
            "domain status" | "status" => {
                if let Some(value) = v.split_whitespace().next() {
                    add(&mut s.status, value);
                }
            }
            _ => {}
        }
    }
    if s == Summary::default() {
        None
    } else {
        Some(s)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_referral_and_query() {
        assert_eq!(
            referral("refer: whois.ripe.net\nwhois: WHOIS.RIPE.NET"),
            Some("whois.ripe.net")
        );
        assert_eq!(
            referral("refer: whois.ripe.net\nwhois: whois.arin.net"),
            None
        );
        for s in [
            "refer: 127.0.0.1",
            "refer: whois.ripe.net:43",
            "refer: whois.ripe.net.evil.net",
        ] {
            assert_eq!(referral(s), None);
        }
        let t = Target::parse("www.nic.kz").unwrap();
        assert_eq!(query(&t, IANA), "kz\r\n");
        assert_eq!(query(&t, "whois.nic.kz"), "www.nic.kz\r\n");
        assert!(Target::parse("abc.kz\r\nother").is_none());
    }
    #[test]
    fn contact_data_not_collected() {
        let s=summarize("Domain Name: TEST.KZ\nRegistrant Email: private@example.org\nName Server: ns1.test.kz\nDomain Status: active https://example.org\nCountry: KZ").unwrap();
        let encoded = serde_json::to_string(&s).unwrap();
        assert!(!encoded.contains("private"));
        assert!(!encoded.contains("https:"));
        assert_eq!(s.nameservers, ["ns1.test.kz"]);
        assert!(summarize("No match for domain").is_none());
    }
}
