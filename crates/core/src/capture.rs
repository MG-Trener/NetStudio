//! Bounded offline capture reader. No networking, file I/O or payload execution.
use serde::Serialize;
use std::net::{Ipv4Addr, Ipv6Addr};

pub mod streaming;

pub const MAX_CAPTURE_BYTES: usize = 8 * 1024 * 1024;
const MAX_PACKETS: usize = 2000;
const MAX_BLOCKS: usize = 20000;
const MAX_INTERFACES: usize = 128;
const PREVIEW_BYTES: usize = 256;
type ParseResult<T> = Result<T, &'static str>;

#[derive(Clone, Copy)]
enum Order {
    Little,
    Big,
}
impl Order {
    fn u16(self, b: &[u8]) -> u16 {
        let a = [b[0], b[1]];
        match self {
            Self::Little => u16::from_le_bytes(a),
            Self::Big => u16::from_be_bytes(a),
        }
    }
    fn u32(self, b: &[u8]) -> u32 {
        let a = [b[0], b[1], b[2], b[3]];
        match self {
            Self::Little => u32::from_le_bytes(a),
            Self::Big => u32::from_be_bytes(a),
        }
    }
    fn u64(self, b: &[u8]) -> u64 {
        let a = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
        match self {
            Self::Little => u64::from_le_bytes(a),
            Self::Big => u64::from_be_bytes(a),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Packet {
    pub number: usize,
    pub timestamp: Option<String>,
    pub section: usize,
    pub interface: u32,
    pub link_type: u16,
    pub captured_length: usize,
    pub original_length: u32,
    pub protocol: &'static str,
    pub source: Option<String>,
    pub destination: Option<String>,
    pub source_port: Option<u16>,
    pub destination_port: Option<u16>,
    pub tcp_flags: Option<u8>,
    pub stream_id: Option<usize>,
    #[serde(skip)]
    pub(crate) tcp_segment: Option<crate::tcp_stream::Segment>,
    pub decode_state: &'static str,
    pub preview: Vec<u8>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    pub format: &'static str,
    pub file_bytes: usize,
    pub parsed_bytes: usize,
    pub limited: bool,
    pub skipped_packet_blocks: usize,
    pub packets: Vec<Packet>,
    pub tcp_streams: crate::tcp_stream::Streams,
}

#[derive(Clone, Copy)]
struct Interface {
    link: u16,
    snap: u32,
    units: Option<u64>,
    offset: i64,
}
impl Interface {
    fn timestamp(self, ticks: u64) -> Option<String> {
        let units = self.units? as u128;
        let ns =
            (ticks as u128 * 1_000_000_000 / units) as i128 + self.offset as i128 * 1_000_000_000;
        let sign = if ns < 0 { "-" } else { "" };
        let abs = ns.unsigned_abs();
        Some(format!(
            "{sign}{}.{:09}",
            abs / 1_000_000_000,
            abs % 1_000_000_000
        ))
    }
    fn check_size(self, captured: usize, original: u32) -> ParseResult<()> {
        if captured > original as usize || (self.snap != 0 && captured > self.snap as usize) {
            return Err("Invalid captured or original packet length");
        }
        Ok(())
    }
}

fn packet(
    number: usize,
    section: usize,
    interface: u32,
    link: u16,
    time: Option<String>,
    original: u32,
    bytes: &[u8],
) -> Packet {
    let mut p = Packet {
        number,
        timestamp: time,
        section,
        interface,
        link_type: link,
        captured_length: bytes.len(),
        original_length: original,
        protocol: "Other",
        source: None,
        destination: None,
        source_port: None,
        destination_port: None,
        tcp_flags: None,
        stream_id: None,
        tcp_segment: None,
        decode_state: "unsupported",
        preview: bytes[..bytes.len().min(PREVIEW_BYTES)].to_vec(),
    };
    decode(&mut p, bytes);
    p
}

fn be16(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}
fn ipv4(b: &[u8]) -> String {
    Ipv4Addr::new(b[0], b[1], b[2], b[3]).to_string()
}
fn ipv6(b: &[u8]) -> String {
    let mut a = [0u8; 16];
    a.copy_from_slice(b);
    Ipv6Addr::from(a).to_string()
}

fn decode(p: &mut Packet, mut b: &[u8]) {
    let kind = match p.link_type {
        1 => {
            p.protocol = "Ethernet";
            if b.len() < 14 {
                p.decode_state = "truncated";
                return;
            }
            let mut kind = be16(&b[12..14]);
            b = &b[14..];
            for _ in 0..2 {
                if !matches!(kind, 0x8100 | 0x88a8) {
                    break;
                }
                if b.len() < 4 {
                    p.decode_state = "truncated";
                    return;
                }
                kind = be16(&b[2..4]);
                b = &b[4..];
            }
            kind
        }
        101 => match b.first().map(|v| v >> 4) {
            Some(4) => 0x0800,
            Some(6) => 0x86dd,
            _ => return,
        },
        228 => 0x0800,
        229 => 0x86dd,
        _ => return,
    };
    match kind {
        0x0800 => {
            p.protocol = "IPv4";
            if b.len() < 20 {
                p.decode_state = "truncated";
                return;
            }
            let header = (b[0] as usize & 15) * 4;
            let total = be16(&b[2..4]) as usize;
            if b[0] >> 4 != 4 || header < 20 || total < header {
                p.decode_state = "malformed";
                return;
            }
            p.source = Some(ipv4(&b[12..16]));
            p.destination = Some(ipv4(&b[16..20]));
            if b.len() < header {
                p.decode_state = "truncated";
                return;
            }
            let fragment = be16(&b[6..8]);
            if fragment & 0x3fff != 0 {
                p.decode_state = "fragment";
                return;
            }
            let next = b[9];
            transport(
                p,
                next,
                &b[header..total.min(b.len())],
                total - header,
                false,
            );
            if total > b.len() && p.decode_state == "decoded" {
                p.decode_state = "truncated";
            }
        }
        0x86dd => {
            p.protocol = "IPv6";
            if b.len() < 40 {
                p.decode_state = "truncated";
                return;
            }
            if b[0] >> 4 != 6 {
                p.decode_state = "malformed";
                return;
            }
            p.source = Some(ipv6(&b[8..24]));
            p.destination = Some(ipv6(&b[24..40]));
            let length = be16(&b[4..6]) as usize;
            let next = b[6];
            if next == 44 {
                p.decode_state = "fragment";
                return;
            }
            if length == 0 || matches!(next, 0 | 43 | 50 | 51 | 60 | 135 | 139 | 140) {
                return;
            }
            transport(p, next, &b[40..(40 + length).min(b.len())], length, true);
            if 40 + length > b.len() && p.decode_state == "decoded" {
                p.decode_state = "truncated";
            }
        }
        0x0806 => {
            p.protocol = "ARP";
            if b.len() < 8 {
                p.decode_state = "truncated";
                return;
            }
            if be16(b) != 1 || be16(&b[2..]) != 0x0800 || b[4] != 6 || b[5] != 4 {
                return;
            }
            if b.len() < 28 {
                p.decode_state = "truncated";
                return;
            }
            p.source = Some(ipv4(&b[14..18]));
            p.destination = Some(ipv4(&b[24..28]));
            p.decode_state = "decoded";
        }
        _ => {}
    }
}

fn transport(p: &mut Packet, next: u8, b: &[u8], declared: usize, v6: bool) {
    match next {
        6 => {
            p.protocol = "TCP";
            if declared < 20 {
                p.decode_state = "malformed";
                return;
            }
            if b.len() < 20 {
                p.decode_state = "truncated";
                return;
            }
            let header = (b[12] as usize >> 4) * 4;
            if header < 20 || header > declared {
                p.decode_state = "malformed";
                return;
            }
            p.source_port = Some(be16(b));
            p.destination_port = Some(be16(&b[2..]));
            p.tcp_flags = Some(b[13]);
            p.decode_state = if b.len() < header {
                "truncated"
            } else {
                "decoded"
            };
            if b.len() >= header {
                let seq = u32::from_be_bytes([b[4], b[5], b[6], b[7]]);
                p.tcp_segment = Some(crate::tcp_stream::Segment {
                    seq,
                    declared: declared - header,
                    data: b[header..].to_vec(),
                });
            }
        }
        17 => {
            p.protocol = "UDP";
            if declared < 8 {
                p.decode_state = "malformed";
                return;
            }
            if b.len() < 8 {
                p.decode_state = "truncated";
                return;
            }
            let length = be16(&b[4..]) as usize;
            if length < 8 || length > declared {
                p.decode_state = "malformed";
                return;
            }
            p.source_port = Some(be16(b));
            p.destination_port = Some(be16(&b[2..]));
            p.decode_state = if b.len() < length {
                "truncated"
            } else {
                "decoded"
            };
        }
        1 if !v6 => {
            p.protocol = "ICMP";
            p.decode_state = if declared < 4 {
                "malformed"
            } else if b.len() < 4 {
                "truncated"
            } else {
                "decoded"
            };
        }
        58 if v6 => {
            p.protocol = "ICMPv6";
            p.decode_state = if declared < 4 {
                "malformed"
            } else if b.len() < 4 {
                "truncated"
            } else {
                "decoded"
            };
        }
        _ => {}
    }
}

pub fn parse(bytes: &[u8]) -> ParseResult<Capture> {
    if bytes.len() > MAX_CAPTURE_BYTES {
        return Err("Capture exceeds 8 MiB limit");
    }
    let magic = bytes.get(..4).ok_or("Missing capture header")?;
    let mut result = Capture {
        format: "PCAP",
        file_bytes: bytes.len(),
        parsed_bytes: 0,
        limited: false,
        skipped_packet_blocks: 0,
        packets: Vec::new(),
        tcp_streams: crate::tcp_stream::Streams {
            limited: false,
            skipped_tcp_packets: 0,
            streams: Vec::new(),
        },
    };
    match magic {
        [0xd4, 0xc3, 0xb2, 0xa1] => classic(bytes, Order::Little, 1_000_000, &mut result)?,
        [0xa1, 0xb2, 0xc3, 0xd4] => classic(bytes, Order::Big, 1_000_000, &mut result)?,
        [0x4d, 0x3c, 0xb2, 0xa1] => classic(bytes, Order::Little, 1_000_000_000, &mut result)?,
        [0xa1, 0xb2, 0x3c, 0x4d] => classic(bytes, Order::Big, 1_000_000_000, &mut result)?,
        [0x0a, 0x0d, 0x0d, 0x0a] => {
            result.format = "PCAPNG";
            pcapng(bytes, &mut result)?;
        }
        _ => return Err("Unsupported capture signature"),
    }
    result.tcp_streams = crate::tcp_stream::reconstruct(&mut result.packets);
    for p in &mut result.packets {
        p.tcp_segment = None;
    }
    Ok(result)
}

fn classic(bytes: &[u8], order: Order, units: u64, result: &mut Capture) -> ParseResult<()> {
    if bytes.len() < 24 {
        return Err("Truncated PCAP header");
    }
    if order.u16(&bytes[4..]) != 2 || order.u16(&bytes[6..]) != 4 {
        return Err("Unsupported PCAP version");
    }
    let snap = order.u32(&bytes[16..]);
    if snap == 0 {
        return Err("Invalid PCAP snapshot length");
    }
    let iface = Interface {
        link: order.u32(&bytes[20..]) as u16,
        snap,
        units: Some(units),
        offset: 0,
    };
    let mut pos = 24;
    while pos < bytes.len() {
        if result.packets.len() == MAX_PACKETS {
            result.limited = true;
            break;
        }
        let b = &bytes[pos..];
        if b.len() < 16 {
            return Err("Truncated PCAP record header");
        }
        let seconds = order.u32(b) as u64;
        let fraction = order.u32(&b[4..]) as u64;
        if fraction >= units {
            return Err("Invalid PCAP timestamp");
        }
        let captured = order.u32(&b[8..]) as usize;
        let original = order.u32(&b[12..]);
        iface.check_size(captured, original)?;
        let payload = b
            .get(
                16..16usize
                    .checked_add(captured)
                    .ok_or("Packet length overflow")?,
            )
            .ok_or("Truncated PCAP packet data")?;
        result.packets.push(packet(
            result.packets.len() + 1,
            1,
            0,
            iface.link,
            iface.timestamp(seconds * units + fraction),
            original,
            payload,
        ));
        pos += 16 + captured;
    }
    result.parsed_bytes = pos;
    Ok(())
}

fn pad4(n: usize) -> ParseResult<usize> {
    n.checked_add(3)
        .map(|v| v & !3)
        .ok_or("Block length overflow")
}

fn read_interface(body: &[u8], order: Order) -> ParseResult<Interface> {
    if body.len() < 8 {
        return Err("Truncated interface block");
    }
    let mut iface = Interface {
        link: order.u16(body),
        snap: order.u32(&body[4..]),
        units: Some(1_000_000),
        offset: 0,
    };
    let mut opts = &body[8..];
    while !opts.is_empty() {
        if opts.len() < 4 {
            return Err("Truncated interface option");
        }
        let code = order.u16(opts);
        let size = order.u16(&opts[2..]) as usize;
        let padded = pad4(size)?;
        if opts.len() < 4 + padded {
            return Err("Invalid interface option length");
        }
        if code == 0 {
            if size != 0 || opts.len() != 4 {
                return Err("Invalid end of options");
            }
            break;
        }
        if code == 9 {
            if size != 1 {
                return Err("Invalid timestamp resolution");
            }
            let value = opts[4];
            iface.units = if value & 128 != 0 {
                2u64.checked_pow((value & 127) as u32)
            } else {
                10u64.checked_pow(value as u32)
            };
        }
        if code == 14 {
            if size != 8 {
                return Err("Invalid timestamp offset");
            }
            iface.offset = order.u64(&opts[4..12]) as i64;
        }
        opts = &opts[4 + padded..];
    }
    Ok(iface)
}

fn pcapng(bytes: &[u8], result: &mut Capture) -> ParseResult<()> {
    let mut pos = 0;
    let mut blocks = 0;
    let mut section = 0;
    let mut order = Order::Little;
    let mut interfaces = Vec::<Interface>::new();
    while pos < bytes.len() {
        if blocks == MAX_BLOCKS || result.packets.len() == MAX_PACKETS {
            result.limited = true;
            break;
        }
        let b = &bytes[pos..];
        if b.len() < 12 {
            return Err("Truncated PCAPNG block header");
        }
        let shb = b[..4] == [0x0a, 0x0d, 0x0d, 0x0a];
        if shb {
            order = match &b[8..12] {
                [0x4d, 0x3c, 0x2b, 0x1a] => Order::Little,
                [0x1a, 0x2b, 0x3c, 0x4d] => Order::Big,
                _ => return Err("Invalid section byte-order magic"),
            };
        } else if section == 0 {
            return Err("Missing PCAPNG section");
        }
        let length = order.u32(&b[4..]) as usize;
        if length < 12 || !length.is_multiple_of(4) || length > b.len() {
            return Err("Invalid PCAPNG block length");
        }
        if order.u32(&b[length - 4..length]) as usize != length {
            return Err("PCAPNG block lengths differ");
        }
        let body = &b[8..length - 4];
        if shb {
            if body.len() < 16 || order.u16(&body[4..]) != 1 {
                return Err("Unsupported PCAPNG section");
            }
            section += 1;
            interfaces.clear();
        } else {
            match order.u32(b) {
                1 => {
                    if interfaces.len() == MAX_INTERFACES {
                        return Err("Too many capture interfaces in section");
                    }
                    interfaces.push(read_interface(body, order)?);
                }
                6 => {
                    if body.len() < 20 {
                        return Err("Truncated enhanced packet block");
                    }
                    let id = order.u32(body);
                    let iface = *interfaces
                        .get(id as usize)
                        .ok_or("Unknown packet interface")?;
                    let ticks = (order.u32(&body[4..]) as u64) << 32 | order.u32(&body[8..]) as u64;
                    let captured = order.u32(&body[12..]) as usize;
                    let original = order.u32(&body[16..]);
                    iface.check_size(captured, original)?;
                    if pad4(captured)? > body.len() - 20 {
                        return Err("Truncated enhanced packet data");
                    }
                    result.packets.push(packet(
                        result.packets.len() + 1,
                        section,
                        id,
                        iface.link,
                        iface.timestamp(ticks),
                        original,
                        &body[20..20 + captured],
                    ));
                }
                3 => {
                    if body.len() < 4 {
                        return Err("Truncated simple packet block");
                    }
                    let iface = *interfaces
                        .first()
                        .ok_or("Missing simple packet interface")?;
                    let original = order.u32(body);
                    let captured = if iface.snap == 0 {
                        original
                    } else {
                        original.min(iface.snap)
                    } as usize;
                    if pad4(captured)? != body.len() - 4 {
                        return Err("Invalid simple packet data length");
                    }
                    result.packets.push(packet(
                        result.packets.len() + 1,
                        section,
                        0,
                        iface.link,
                        None,
                        original,
                        &body[4..4 + captured],
                    ));
                }
                2 => result.skipped_packet_blocks += 1, // obsolete packet block
                _ => {} // options/unknown metadata are not interpreted
            }
        }
        pos += length;
        blocks += 1;
    }
    result.parsed_bytes = pos;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn udp() -> Vec<u8> {
        let mut b = vec![0; 42];
        b[12..14].copy_from_slice(&[8, 0]);
        b[14] = 0x45;
        b[16..18].copy_from_slice(&28u16.to_be_bytes());
        b[23] = 17;
        b[26..30].copy_from_slice(&[192, 0, 2, 1]);
        b[30..34].copy_from_slice(&[192, 0, 2, 2]);
        b[34..36].copy_from_slice(&1234u16.to_be_bytes());
        b[36..38].copy_from_slice(&9507u16.to_be_bytes());
        b[38..40].copy_from_slice(&8u16.to_be_bytes());
        b
    }

    fn pcap(frame: &[u8]) -> Vec<u8> {
        let mut b = vec![0xd4, 0xc3, 0xb2, 0xa1, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        for v in [65535, 1, 10, 500000, frame.len() as u32, frame.len() as u32] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(frame);
        b
    }
    fn block(dst: &mut Vec<u8>, kind: u32, body: &[u8]) {
        let n = (12 + body.len()) as u32;
        dst.extend_from_slice(&kind.to_le_bytes());
        dst.extend_from_slice(&n.to_le_bytes());
        dst.extend_from_slice(body);
        dst.extend_from_slice(&n.to_le_bytes());
    }
    #[test]
    fn classic_udp_and_truncated_record() {
        let mut b = pcap(&udp());
        let c = parse(&b).unwrap();
        assert_eq!(c.packets[0].protocol, "UDP");
        assert_eq!(c.packets[0].destination_port, Some(9507));
        assert_eq!(c.packets[0].timestamp.as_deref(), Some("10.500000000"));
        b.pop();
        assert!(parse(&b).is_err());
    }
    #[test]
    fn enhanced_packet_and_bad_trailer() {
        let mut b = Vec::new();
        let mut shb = vec![0x4d, 0x3c, 0x2b, 0x1a, 1, 0, 0, 0];
        shb.extend_from_slice(&[255; 8]);
        block(&mut b, 0x0a0d0d0a, &shb);
        block(&mut b, 1, &[1, 0, 0, 0, 255, 255, 0, 0]);
        let mut epb = Vec::new();
        for v in [0u32, 0, 1500000, 42, 42] {
            epb.extend_from_slice(&v.to_le_bytes());
        }
        epb.extend_from_slice(&udp());
        epb.extend_from_slice(&[0, 0]);
        block(&mut b, 6, &epb);
        let c = parse(&b).unwrap();
        assert_eq!(c.format, "PCAPNG");
        assert_eq!(c.packets[0].timestamp.as_deref(), Some("1.500000000"));
        assert_eq!(c.packets[0].captured_length, 42);
        *b.last_mut().unwrap() = 1;
        assert!(parse(&b).is_err());
    }
    #[test]
    fn big_endian_nanosecond_capture_and_packet_limit() {
        let frame = udp();
        let mut b = vec![0xa1, 0xb2, 0x3c, 0x4d, 0, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0];
        for v in [65535u32, 1, 10, 123, 42, 42] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.extend_from_slice(&frame);
        let c = parse(&b).unwrap();
        assert_eq!(c.packets[0].timestamp.as_deref(), Some("10.000000123"));
        assert_eq!(c.packets[0].link_type, 1);
        let mut many = pcap(&[]);
        let record = many[24..].to_vec();
        for _ in 0..MAX_PACKETS {
            many.extend_from_slice(&record);
        }
        let c = parse(&many).unwrap();
        assert!(c.limited);
        assert_eq!(c.packets.len(), MAX_PACKETS);
        assert!(c.parsed_bytes < c.file_bytes);
    }
    #[test]
    fn invalid_interface_and_fragment_do_not_produce_ports() {
        let mut frame = udp();
        frame[20..22].copy_from_slice(&0x2000u16.to_be_bytes());
        let c = parse(&pcap(&frame)).unwrap();
        assert_eq!(c.packets[0].decode_state, "fragment");
        assert_eq!(c.packets[0].destination_port, None);
        let mut b = Vec::new();
        let mut shb = vec![0x4d, 0x3c, 0x2b, 0x1a, 1, 0, 0, 0];
        shb.extend_from_slice(&[255; 8]);
        block(&mut b, 0x0a0d0d0a, &shb);
        block(&mut b, 6, &[0; 20]);
        assert!(parse(&b).is_err());
    }
    #[test]
    fn tcp_payload_is_reconstructed_from_capture_not_packet_preview() {
        let mut frame = vec![0u8; 14 + 20 + 20 + 300];
        frame[12..14].copy_from_slice(&[8, 0]);
        frame[14] = 0x45;
        frame[16..18].copy_from_slice(&340u16.to_be_bytes());
        frame[23] = 6;
        frame[26..30].copy_from_slice(&[192, 0, 2, 1]);
        frame[30..34].copy_from_slice(&[192, 0, 2, 2]);
        frame[34..36].copy_from_slice(&1234u16.to_be_bytes());
        frame[36..38].copy_from_slice(&9507u16.to_be_bytes());
        frame[38..42].copy_from_slice(&100u32.to_be_bytes());
        frame[46] = 0x50;
        frame[47] = 0x18;
        frame[54..].fill(b'A');
        let c = parse(&pcap(&frame)).unwrap();
        assert_eq!(c.packets[0].preview.len(), 256);
        assert_eq!(c.packets[0].stream_id, Some(1));
        assert!(c.packets[0].tcp_segment.is_none());
        assert_eq!(
            c.tcp_streams.streams[0].a_to_b.ranges[0].bytes,
            vec![b'A'; 300]
        );
    }
    #[test]
    fn every_short_header_is_safe() {
        for n in 0..42 {
            let f = udp();
            let c = parse(&pcap(&f[..n])).unwrap();
            assert_eq!(c.packets[0].captured_length, n);
        }
        assert!(parse(&vec![0; MAX_CAPTURE_BYTES + 1]).is_err());
    }
}
