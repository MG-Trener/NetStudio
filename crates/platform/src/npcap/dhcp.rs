//! Narrow DHCPv4 server-reply parser: direct Ethernet/IPv4/UDP, one VLAN.
//! Never retain packet contents, host names, client identifiers or lease data.
use serde::Serialize;
use std::net::Ipv4Addr;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DhcpEvidence {
    pub ip: Ipv4Addr,
    pub mac: String,
    pub server: Ipv4Addr,
    pub network: Ipv4Addr,
    pub prefix: u8,
    pub router: Option<Ipv4Addr>,
    pub kind: &'static str,
}
#[cfg(any(windows, test))]
fn ip(bytes: &[u8]) -> Option<Ipv4Addr> {
    Some(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?))
}
#[cfg(any(windows, test))]
fn word(bytes: &[u8]) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}
#[cfg(any(windows, test))]
fn usable(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified() && !ip.is_broadcast() && !ip.is_multicast() && !ip.is_loopback()
}
#[cfg(any(windows, test))]
pub(super) fn parse(frame: &[u8]) -> Option<DhcpEvidence> {
    let mut offset = 14;
    let mut proto = word(frame.get(12..14)?)?;
    if matches!(proto, 0x8100 | 0x88a8) {
        proto = word(frame.get(16..18)?)?;
        offset += 4;
    }
    if proto != 0x0800 {
        return None;
    }
    let packet = frame.get(offset..)?;
    let first = *packet.first()?;
    let ihl = usize::from(first & 15) * 4;
    if first >> 4 != 4 || ihl < 20 || *packet.get(9)? != 17 {
        return None;
    }
    // Refuse fragmented packets (MF or nonzero fragment offset).
    if word(packet.get(6..8)?)? & 0x3fff != 0 {
        return None;
    }
    let total = usize::from(word(packet.get(2..4)?)?);
    let udp = packet.get(ihl..total)?;
    if word(udp.get(..2)?)? != 67 || word(udp.get(2..4)?)? != 68 {
        return None;
    }
    let len = usize::from(word(udp.get(4..6)?)?);
    if len != udp.len() {
        return None;
    }
    let bootp = udp.get(8..len)?;
    if bootp.get(..3)? != [2, 1, 6] || bootp.get(24..28)? != [0; 4]
        || bootp.get(236..240)? != [99, 130, 83, 99] {
        return None;
    }
    let address = ip(bootp.get(16..20)?)?;
    let mac = bootp.get(28..34)?;
    if !usable(address) || mac[0] & 1 != 0 || mac.iter().all(|b| *b == 0) {
        return None;
    }
    let mut mask = None;
    let mut router = None;
    let mut kind = None;
    let mut server = None;
    let mut options = bootp.get(240..)?;
    let mut ended = false;
    while let Some((&code, rest)) = options.split_first() {
        options = rest;
        if code == 0 { continue; }
        if code == 255 { ended = true; break; }
        let (&size, rest) = options.split_first()?;
        let value = rest.get(..usize::from(size))?;
        options = rest.get(usize::from(size)..)?;
        match code {
            1 if mask.is_none() => mask = Some(ip(value)?),
            3 if router.is_none() && !value.is_empty() && value.len() % 4 == 0 => {
                router = Some(ip(value.get(..4)?)?);
            }
            53 if kind.is_none() => kind = Some(match value {
                [2] => "offer",
                [5] => "ack",
                _ => return None,
            }),
            54 if server.is_none() => server = Some(ip(value)?),
            // Duplicate critical options or option overload: refuse instead
            // of guessing or silently ignoring conflicting configuration.
            1 | 3 | 52 | 53 | 54 => return None,
            _ => {}
        }
    }
    if !ended { return None; }
    let server = server?;
    let kind = kind?;
    let mask = u32::from(mask?);
    let prefix = mask.leading_ones() as u8;
    if !(1..=30).contains(&prefix) || mask != u32::MAX << (32 - prefix) || !usable(server) {
        return None;
    }
    let network = u32::from(address) & mask;
    let broadcast = network | !mask;
    if u32::from(address) == network || u32::from(address) == broadcast {
        return None;
    }
    // The first advertised router is evidence, not a verified default route.
    if router.is_some_and(|r| !usable(r) || u32::from(r) & mask != network
        || u32::from(r) == network || u32::from(r) == broadcast) {
        return None;
    }
    Some(DhcpEvidence {
        ip: address,
        mac: mac.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":"),
        server,
        network: Ipv4Addr::from(network),
        prefix,
        router,
        kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(options: &[u8]) -> Vec<u8> {
        let mut f = vec![0; 14 + 20 + 8 + 240];
        f[12..14].copy_from_slice(&[8, 0]);
        f[14] = 0x45;
        f[23] = 17;
        f[34..38].copy_from_slice(&[0, 67, 0, 68]);
        f[42..45].copy_from_slice(&[2, 1, 6]);
        f[58..62].copy_from_slice(&[192, 168, 50, 106]);
        f[70..76].copy_from_slice(&[2, 1, 2, 3, 4, 5]);
        f[278..282].copy_from_slice(&[99, 130, 83, 99]);
        f.extend_from_slice(options);
        let total = (f.len() - 14) as u16;
        let udp = total - 20;
        f[16..18].copy_from_slice(&total.to_be_bytes());
        f[38..40].copy_from_slice(&udp.to_be_bytes());
        f
    }
    const OPTIONS: &[u8] = &[53, 1, 5, 1, 4, 255, 255, 255, 0, 3, 4, 192, 168, 50, 1,
        54, 4, 192, 168, 50, 2, 255];
    #[test]
    fn extracts_ack_network_and_router() {
        let row = parse(&frame(OPTIONS)).unwrap();
        assert_eq!(row.kind, "ack");
        assert_eq!(row.network, Ipv4Addr::new(192, 168, 50, 0));
        assert_eq!(row.prefix, 24);
        assert_eq!(row.mac, "02:01:02:03:04:05");
        assert_eq!(row.router, Some(Ipv4Addr::new(192, 168, 50, 1)));
    }
    #[test]
    fn refuses_truncated_fragmented_overloaded_or_conflicting_data() {
        let f = frame(OPTIONS);
        assert!(parse(&f[..f.len()-1]).is_none());
        let mut fragmented = f.clone();
        fragmented[20] = 0x20;
        assert!(parse(&fragmented).is_none());
        let mut invalid = OPTIONS.to_vec();
        invalid[7] = 1;
        assert!(parse(&frame(&invalid)).is_none());
        let mut duplicate = OPTIONS[..OPTIONS.len()-1].to_vec();
        duplicate.extend_from_slice(&[1, 4, 255, 255, 0, 0, 255]);
        assert!(parse(&frame(&duplicate)).is_none());
    }
    #[test]
    fn accepts_one_vlan_and_offer_without_claiming_lease() {
        let mut options = OPTIONS.to_vec();
        options[2] = 2;
        let mut f = frame(&options);
        f.splice(12..12, [0x81, 0, 0, 7]);
        assert_eq!(parse(&f).unwrap().kind, "offer");
    }
}
