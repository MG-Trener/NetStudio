//! Incremental offline PCAP/PCAPNG parser. No file paths or disk staging.
use super::*;

pub const MAX_STREAM_FILE: usize = 256 * 1024 * 1024;
pub const MAX_CHUNK: usize = 256 * 1024;
const MAX_RECORD: usize = 1024 * 1024;
const PACKET_LIMIT: usize = 50_000;
const BLOCK_LIMIT: usize = 200_000;
const TCP_BUDGET: usize = 8 * 1024 * 1024;
const TCP_PACKET_LIMIT: usize = 2000;

#[derive(Clone, Copy)]
enum Format {
    Unknown,
    Classic(Order, Interface),
    Ng,
}

pub struct Reader {
    format: Format,
    result: Capture,
    pending: Vec<u8>,
    received: usize,
    blocks: usize,
    section: usize,
    order: Order,
    interfaces: Vec<Interface>,
    tcp_bytes: usize,
    tcp_limited: bool,
}

impl Reader {
    pub fn new(size: usize) -> ParseResult<Self> {
        if !(4..=MAX_STREAM_FILE).contains(&size) {
            return Err("Capture must contain 4 bytes to 256 MiB");
        }
        Ok(Self {
            format: Format::Unknown,
            result: Capture {
                format: "PCAP",
                file_bytes: size,
                parsed_bytes: 0,
                limited: false,
                skipped_packet_blocks: 0,
                packets: Vec::new(),
                tcp_streams: crate::tcp_stream::Streams {
                    limited: false,
                    skipped_tcp_packets: 0,
                    streams: Vec::new(),
                },
            },
            pending: Vec::new(),
            received: 0,
            blocks: 0,
            section: 0,
            order: Order::Little,
            interfaces: Vec::new(),
            tcp_bytes: 0,
            tcp_limited: false,
        })
    }

    pub fn received(&self) -> usize {
        self.received
    }
    pub fn parsed(&self) -> usize {
        self.result.parsed_bytes
    }
    pub fn packets(&self) -> usize {
        self.result.packets.len()
    }
    pub fn limited(&self) -> bool {
        self.result.limited
    }

    pub fn feed(&mut self, offset: usize, bytes: &[u8]) -> ParseResult<()> {
        if offset != self.received
            || bytes.is_empty()
            || bytes.len() > MAX_CHUNK
            || bytes.len() > self.result.file_bytes - self.received
            || self.result.limited
        {
            return Err("Invalid capture chunk offset or size");
        }
        self.received += bytes.len();
        let mut pending = std::mem::take(&mut self.pending);
        pending.extend_from_slice(bytes);
        let mut pos = 0;
        while pos < pending.len() {
            if self.result.packets.len() >= PACKET_LIMIT || self.blocks >= BLOCK_LIMIT {
                self.result.limited = true;
                break;
            }
            let b = &pending[pos..];
            let consumed = match self.format {
                Format::Unknown => self.header(b)?,
                Format::Classic(order, iface) => self.classic_record(b, order, iface)?,
                Format::Ng => self.ng_block(b)?,
            };
            if consumed == 0 {
                break;
            }
            pos += consumed;
            self.result.parsed_bytes += consumed;
        }
        if self.result.parsed_bytes < self.result.file_bytes
            && (self.result.packets.len() >= PACKET_LIMIT || self.blocks >= BLOCK_LIMIT)
        {
            self.result.limited = true;
        }
        if !self.result.limited {
            pending.drain(..pos);
            if pending.len() > MAX_RECORD {
                return Err("Capture record exceeds 1 MiB");
            }
            self.pending = pending;
        }
        Ok(())
    }

    fn header(&mut self, b: &[u8]) -> ParseResult<usize> {
        if b.len() < 4 {
            return Ok(0);
        }
        let (order, units) = match &b[..4] {
            [0xd4, 0xc3, 0xb2, 0xa1] => (Order::Little, 1_000_000),
            [0xa1, 0xb2, 0xc3, 0xd4] => (Order::Big, 1_000_000),
            [0x4d, 0x3c, 0xb2, 0xa1] => (Order::Little, 1_000_000_000),
            [0xa1, 0xb2, 0x3c, 0x4d] => (Order::Big, 1_000_000_000),
            [0x0a, 0x0d, 0x0d, 0x0a] => {
                self.format = Format::Ng;
                self.result.format = "PCAPNG";
                return self.ng_block(b);
            }
            _ => return Err("Unsupported capture signature"),
        };
        if b.len() < 24 {
            return Ok(0);
        }
        if order.u16(&b[4..]) != 2 || order.u16(&b[6..]) != 4 {
            return Err("Unsupported PCAP version");
        }
        let snap = order.u32(&b[16..]);
        if snap == 0 {
            return Err("Invalid PCAP snapshot length");
        }
        self.format = Format::Classic(
            order,
            Interface {
                link: order.u32(&b[20..]) as u16,
                snap,
                units: Some(units),
                offset: 0,
            },
        );
        Ok(24)
    }

    fn push(&mut self, mut p: Packet) {
        if let Some(segment) = &p.tcp_segment {
            if self.tcp_limited
                || self.result.packets.len() >= TCP_PACKET_LIMIT
                || segment.data.len() > TCP_BUDGET - self.tcp_bytes
            {
                self.tcp_limited = true;
                p.tcp_segment = None;
            } else {
                self.tcp_bytes += segment.data.len();
            }
        }
        self.result.packets.push(p);
    }

    fn classic_record(&mut self, b: &[u8], order: Order, iface: Interface) -> ParseResult<usize> {
        if b.len() < 16 {
            return Ok(0);
        }
        let seconds = order.u32(b) as u64;
        let fraction = order.u32(&b[4..]) as u64;
        let units = iface.units.ok_or("Invalid PCAP timestamp units")?;
        if fraction >= units {
            return Err("Invalid PCAP timestamp");
        }
        let captured = order.u32(&b[8..]) as usize;
        let original = order.u32(&b[12..]);
        iface.check_size(captured, original)?;
        let length = 16usize
            .checked_add(captured)
            .ok_or("Packet length overflow")?;
        if length > MAX_RECORD {
            return Err("Capture record exceeds 1 MiB");
        }
        if b.len() < length {
            return Ok(0);
        }
        self.push(packet(
            self.packets() + 1,
            1,
            0,
            iface.link,
            iface.timestamp(seconds * units + fraction),
            original,
            &b[16..length],
        ));
        self.blocks += 1;
        Ok(length)
    }

    fn ng_block(&mut self, b: &[u8]) -> ParseResult<usize> {
        if b.len() < 12 {
            return Ok(0);
        }
        let shb = b[..4] == [0x0a, 0x0d, 0x0d, 0x0a];
        let order = if shb {
            match &b[8..12] {
                [0x4d, 0x3c, 0x2b, 0x1a] => Order::Little,
                [0x1a, 0x2b, 0x3c, 0x4d] => Order::Big,
                _ => return Err("Invalid section byte-order magic"),
            }
        } else {
            if self.section == 0 {
                return Err("Missing PCAPNG section");
            }
            self.order
        };
        let length = order.u32(&b[4..]) as usize;
        if length < 12 || !length.is_multiple_of(4) {
            return Err("Invalid PCAPNG block length");
        }
        if length > MAX_RECORD {
            return Err("Capture block exceeds 1 MiB");
        }
        if b.len() < length {
            return Ok(0);
        }
        if order.u32(&b[length - 4..length]) as usize != length {
            return Err("PCAPNG block lengths differ");
        }
        let body = &b[8..length - 4];
        if shb {
            if body.len() < 16 || order.u16(&body[4..]) != 1 {
                return Err("Unsupported PCAPNG section");
            }
            self.section += 1;
            self.order = order;
            self.interfaces.clear();
        } else {
            match order.u32(b) {
                1 => {
                    if self.interfaces.len() == MAX_INTERFACES {
                        return Err("Too many capture interfaces in section");
                    }
                    self.interfaces.push(read_interface(body, order)?);
                }
                6 => {
                    if body.len() < 20 {
                        return Err("Truncated enhanced packet block");
                    }
                    let id = order.u32(body);
                    let iface = *self
                        .interfaces
                        .get(id as usize)
                        .ok_or("Unknown packet interface")?;
                    let ticks = (order.u32(&body[4..]) as u64) << 32 | order.u32(&body[8..]) as u64;
                    let captured = order.u32(&body[12..]) as usize;
                    let original = order.u32(&body[16..]);
                    iface.check_size(captured, original)?;
                    if pad4(captured)? > body.len() - 20 {
                        return Err("Truncated enhanced packet data");
                    }
                    self.push(packet(
                        self.packets() + 1,
                        self.section,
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
                    let iface = *self
                        .interfaces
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
                    self.push(packet(
                        self.packets() + 1,
                        self.section,
                        0,
                        iface.link,
                        None,
                        original,
                        &body[4..4 + captured],
                    ));
                }
                2 => self.result.skipped_packet_blocks += 1,
                _ => {}
            }
        }
        self.blocks += 1;
        Ok(length)
    }

    pub fn finish(mut self) -> ParseResult<Capture> {
        if !self.result.limited
            && (self.received != self.result.file_bytes
                || !self.pending.is_empty()
                || matches!(self.format, Format::Unknown)
                || (matches!(self.format, Format::Ng) && self.section == 0))
        {
            return Err("Incomplete or truncated capture");
        }
        self.result.tcp_streams = crate::tcp_stream::reconstruct(&mut self.result.packets);
        self.result.tcp_streams.limited |= self.tcp_limited || self.result.limited;
        for p in &mut self.result.packets {
            p.tcp_segment = None;
        }
        Ok(self.result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn classic() -> Vec<u8> {
        let mut b = vec![0xd4, 0xc3, 0xb2, 0xa1, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        b.extend_from_slice(&65535u32.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&[0; 16]);
        }
        b
    }
    fn ng() -> Vec<u8> {
        let mut b = Vec::new();
        for v in [
            0x0a0d0d0au32,
            28,
            0x1a2b3c4d,
            1,
            u32::MAX,
            u32::MAX,
            28,
            1,
            20,
            1,
            65535,
            20,
            3,
            16,
            0,
            16,
        ] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }
    #[test]
    fn chunk_boundaries_match_existing_parser() {
        for b in [classic(), ng()] {
            let expected = serde_json::to_value(parse(&b).unwrap()).unwrap();
            for n in 1..=b.len() {
                let mut r = Reader::new(b.len()).unwrap();
                for chunk in b.chunks(n) {
                    r.feed(r.received(), chunk).unwrap();
                }
                assert_eq!(serde_json::to_value(r.finish().unwrap()).unwrap(), expected);
            }
        }
    }
    #[test]
    fn packet_cap_returns_only_validated_prefix() {
        let mut b = classic();
        b.truncate(24);
        b.resize(24 + 16 * (PACKET_LIMIT + 1), 0);
        let mut r = Reader::new(b.len()).unwrap();
        for chunk in b.chunks(MAX_CHUNK) {
            r.feed(r.received(), chunk).unwrap();
            if r.limited() {
                break;
            }
        }
        let c = r.finish().unwrap();
        assert_eq!(c.packets.len(), PACKET_LIMIT);
        assert_eq!(c.parsed_bytes, 24 + 16 * PACKET_LIMIT);
        assert!(c.limited);
        assert!(c.tcp_streams.limited);
    }

    #[test]
    fn invalid_offset_truncation_and_oversize_rejected() {
        let b = classic();
        let mut r = Reader::new(b.len()).unwrap();
        assert!(r.feed(1, &b).is_err());
        r.feed(0, &b[..b.len() - 1]).unwrap();
        assert!(r.finish().is_err());
        assert!(Reader::new(MAX_STREAM_FILE + 1).is_err());
        let mut b = classic();
        b[16..20].copy_from_slice(&(MAX_RECORD as u32).to_le_bytes());
        b[32..36].copy_from_slice(&(MAX_RECORD as u32).to_le_bytes());
        b[36..40].copy_from_slice(&(MAX_RECORD as u32).to_le_bytes());
        let mut r = Reader::new(b.len()).unwrap();
        assert!(r.feed(0, &b).is_err());
    }
}
