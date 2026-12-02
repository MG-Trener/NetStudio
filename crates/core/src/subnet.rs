//! Pure, bounded CIDR comparison and subdivision.
use crate::{calculate, ErrorDto};
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Copy)]
struct Network {
    start: u128,
    end: u128,
    prefix: u8,
    bits: u8,
}

fn address_value(ip: IpAddr) -> (u128, u8) {
    match ip {
        IpAddr::V4(v) => (u128::from(u32::from(v)), 32),
        IpAddr::V6(v) => (u128::from(v), 128),
    }
}

fn display(value: u128, bits: u8) -> String {
    if bits == 32 {
        Ipv4Addr::from(value as u32).to_string()
    } else {
        Ipv6Addr::from(value).to_string()
    }
}

fn network(input: &str) -> Result<Network, ErrorDto> {
    if input.len() > 128 {
        return Err(ErrorDto::validation("Input is too long"));
    }
    let calc = calculate(input)?;
    let ip: IpAddr = calc
        .network
        .parse()
        .map_err(|_| ErrorDto::validation("Invalid network"))?;
    let (start, bits) = address_value(ip);
    let host_bits = bits - calc.prefix;
    let suffix = if host_bits == 128 {
        u128::MAX
    } else {
        (1u128 << host_bits) - 1
    };
    Ok(Network {
        start,
        end: start | suffix,
        prefix: calc.prefix,
        bits,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub same_family: bool,
    pub overlaps: bool,
    pub first_contains_second: bool,
    pub second_contains_first: bool,
}

pub fn compare(first: &str, second: &str) -> Result<Comparison, ErrorDto> {
    let a = network(first)?;
    let b = network(second)?;
    let same_family = a.bits == b.bits;
    Ok(Comparison {
        same_family,
        overlaps: same_family && a.start <= b.end && b.start <= a.end,
        first_contains_second: same_family && a.start <= b.start && a.end >= b.end,
        second_contains_first: same_family && b.start <= a.start && b.end >= a.end,
    })
}

pub fn contains(cidr: &str, address: &str) -> Result<bool, ErrorDto> {
    let net = network(cidr)?;
    if address.len() > 64 {
        return Err(ErrorDto::validation("Invalid IP address"));
    }
    let ip = address
        .trim()
        .parse()
        .map_err(|_| ErrorDto::validation("Invalid IP address"))?;
    let (value, bits) = address_value(ip);
    Ok(bits == net.bits && net.start <= value && value <= net.end)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subnets {
    pub total: String,
    pub items: Vec<String>,
    pub truncated: bool,
}

pub fn split(cidr: &str, prefix: u8) -> Result<Subnets, ErrorDto> {
    let net = network(cidr)?;
    if prefix < net.prefix || prefix > net.bits {
        return Err(ErrorDto::validation(
            "New prefix must be within the network",
        ));
    }
    let delta = prefix - net.prefix;
    let total = if delta == 128 {
        "340282366920938463463374607431768211456".to_owned()
    } else {
        (1u128 << delta).to_string()
    };
    let count = if delta >= 8 { 256 } else { 1usize << delta };
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        let start = if index == 0 {
            net.start
        } else {
            net.start + ((index as u128) << (net.bits - prefix))
        };
        items.push(format!("{}/{prefix}", display(start, net.bits)));
    }
    Ok(Subnets {
        total,
        items,
        truncated: delta > 8,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_and_contains() {
        let a = compare("192.168.1.5/24", "192.168.1.128/25").unwrap();
        assert!(a.same_family && a.overlaps && a.first_contains_second);
        assert!(!a.second_contains_first);
        assert!(
            !compare("192.168.1.0/24", "192.168.2.0/24")
                .unwrap()
                .overlaps
        );
        assert!(!compare("0.0.0.0/0", "::/0").unwrap().same_family);
        assert!(contains("::/0", "ffff::1").unwrap());
        assert!(!contains("::/0", "127.0.0.1").unwrap());
        assert!(contains("192.0.2.0/31", "192.0.2.1").unwrap());
        assert!(!contains("192.0.2.0/31", "192.0.2.2").unwrap());
    }

    #[test]
    fn subnet_boundaries() {
        let split = split("192.0.2.9/24", 26).unwrap();
        assert_eq!(split.total, "4");
        assert_eq!(
            split.items,
            [
                "192.0.2.0/26",
                "192.0.2.64/26",
                "192.0.2.128/26",
                "192.0.2.192/26"
            ]
        );
        assert!(!split.truncated);
        let huge = super::split("::/0", 128).unwrap();
        assert_eq!(huge.total, "340282366920938463463374607431768211456");
        assert_eq!(huge.items.len(), 256);
        assert!(huge.truncated);
        assert_eq!(super::split("::/0", 0).unwrap().items, ["::/0"]);
        assert!(super::split("192.0.2.0/24", 23).is_err());
        assert!(super::split("192.0.2.0/24", 33).is_err());
    }

    #[test]
    fn subdivisions_partition_small_ipv4_networks() {
        for base in 24..=32 {
            for child in base..=32 {
                let parent = format!("192.0.2.123/{base}");
                let children = split(&parent, child).unwrap();
                for item in &children.items {
                    assert!(compare(&parent, item).unwrap().first_contains_second);
                }
                for pair in children.items.windows(2) {
                    assert!(!compare(&pair[0], &pair[1]).unwrap().overlaps);
                }
            }
        }
    }
}
