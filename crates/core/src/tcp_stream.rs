//! Bounded, best-effort offline TCP reconstruction. No packets are sent.
use crate::capture::Packet;
use serde::Serialize;
use std::collections::HashMap;

const MAX_STREAMS: usize = 128;
const MAX_DIRECTION_SPAN: usize = 32 * 1024;
const MAX_TOTAL_SPAN: usize = 256 * 1024;
const MAX_RANGES: usize = 128;

#[derive(Debug)]
pub(crate) struct Segment {
    pub seq: u32,
    pub declared: usize,
    pub data: Vec<u8>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Range {
    pub offset: usize,
    pub length: usize,
    pub kind: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Direction {
    pub packets: usize,
    pub syn_seen: bool,
    pub observed_bytes: usize,
    pub duplicate_bytes: usize,
    pub conflict_bytes: usize,
    pub gap_bytes: usize,
    pub limited: bool,
    pub ranges: Vec<Range>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    pub id: usize,
    pub section: usize,
    pub interface: u32,
    pub endpoint_a: String,
    pub endpoint_b: String,
    pub a_to_b: Direction,
    pub b_to_a: Direction,
    pub reset_seen: bool,
    pub fin_both: bool,
    pub ambiguous: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Streams {
    pub limited: bool,
    pub skipped_tcp_packets: usize,
    pub streams: Vec<Stream>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Endpoint(String, u16);
impl Endpoint {
    fn display(&self) -> String {
        if self.0.contains(':') {
            format!("[{}]:{}", self.0, self.1)
        } else {
            format!("{}:{}", self.0, self.1)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    section: usize,
    interface: u32,
    a: Endpoint,
    b: Endpoint,
}

struct Group {
    key: Key,
    directions: [Vec<usize>; 2],
    initial_syn: [Option<u32>; 2],
    fin: [bool; 2],
    reset: bool,
    ambiguous: bool,
}

impl Group {
    fn new(key: Key) -> Self {
        Self {
            key,
            directions: [Vec::new(), Vec::new()],
            initial_syn: [None, None],
            fin: [false; 2],
            reset: false,
            ambiguous: false,
        }
    }
    fn closed(&self) -> bool {
        self.reset || self.fin.iter().all(|v| *v)
    }
}

fn key(p: &Packet) -> Option<(Key, usize)> {
    let src = Endpoint(p.source.clone()?, p.source_port?);
    let dst = Endpoint(p.destination.clone()?, p.destination_port?);
    if src == dst {
        return None;
    }
    let (a, b, direction) = if src < dst {
        (src, dst, 0)
    } else {
        (dst, src, 1)
    };
    Some((
        Key {
            section: p.section,
            interface: p.interface,
            a,
            b,
        },
        direction,
    ))
}

fn flags(p: &Packet) -> u8 {
    p.tcp_flags.unwrap_or(0)
}
fn payload_start(p: &Packet) -> u32 {
    // SYN occupies one sequence number before data.
    p.tcp_segment
        .as_ref()
        .expect("grouped TCP segment")
        .seq
        .wrapping_add(u32::from(flags(p) & 2 != 0))
}
fn relative(seq: u32, anchor: u32) -> i64 {
    i64::from(seq.wrapping_sub(anchor) as i32)
}

pub(crate) fn reconstruct(packets: &mut [Packet]) -> Streams {
    let mut groups = Vec::<Group>::new();
    let mut latest = HashMap::<Key, usize>::new();
    let mut skipped = 0;
    let mut limited = false;
    for (idx, p) in packets.iter_mut().enumerate() {
        if p.protocol != "TCP" {
            continue;
        }
        let Some(segment) = p.tcp_segment.as_ref() else {
            skipped += 1;
            continue;
        };
        let Some((key, direction)) = key(p) else {
            skipped += 1;
            continue;
        };
        let f = flags(p);
        let initial = f & 0x12 == 0x02;
        let existing = latest.get(&key).copied();
        let fresh = match existing {
            None => true,
            Some(i) if initial => {
                let g = &groups[i];
                g.closed()
                    || match g.initial_syn[direction] {
                        Some(seq) => seq != segment.seq,
                        None => !g.directions[direction].is_empty(),
                    }
            }
            _ => false,
        };
        let group_id = if fresh {
            if groups.len() == MAX_STREAMS {
                // Never append a later epoch to an earlier stream after a cap.
                latest.remove(&key);
                limited = true;
                skipped += 1;
                continue;
            }
            let i = groups.len();
            if let Some(old) = existing {
                if !groups[old].closed() {
                    groups[old].ambiguous = true;
                }
            }
            groups.push(Group::new(key.clone()));
            latest.insert(key, i);
            i
        } else {
            existing.expect("existing group")
        };
        let g = &mut groups[group_id];
        if g.closed() && !initial && segment.declared != 0 {
            g.ambiguous = true;
        }
        if f & 2 != 0 {
            if g.initial_syn[direction].is_some_and(|seq| seq != segment.seq) {
                g.ambiguous = true;
            }
            g.initial_syn[direction].get_or_insert(segment.seq);
        }
        if f & 1 != 0 {
            g.fin[direction] = true;
        }
        if f & 4 != 0 {
            g.reset = true;
        }
        g.directions[direction].push(idx);
        p.stream_id = Some(group_id + 1);
    }
    let mut budget = MAX_TOTAL_SPAN;
    let mut streams = Vec::with_capacity(groups.len());
    for (idx, g) in groups.into_iter().enumerate() {
        let a_to_b = assemble(packets, &g.directions[0], &mut budget);
        let b_to_a = assemble(packets, &g.directions[1], &mut budget);
        limited |= a_to_b.limited || b_to_a.limited;
        streams.push(Stream {
            id: idx + 1,
            section: g.key.section,
            interface: g.key.interface,
            endpoint_a: g.key.a.display(),
            endpoint_b: g.key.b.display(),
            a_to_b,
            b_to_a,
            reset_seen: g.reset,
            fin_both: g.fin.iter().all(|v| *v),
            ambiguous: g.ambiguous,
        });
    }
    Streams {
        limited,
        skipped_tcp_packets: skipped,
        streams,
    }
}

fn assemble(packets: &[Packet], indices: &[usize], budget: &mut usize) -> Direction {
    let mut out = Direction {
        packets: indices.len(),
        syn_seen: false,
        observed_bytes: 0,
        duplicate_bytes: 0,
        conflict_bytes: 0,
        gap_bytes: 0,
        limited: false,
        ranges: Vec::new(),
    };
    let syn = indices
        .iter()
        .copied()
        .find(|&i| flags(&packets[i]) & 2 != 0);
    out.syn_seen = syn.is_some();
    let data_indices: Vec<_> = indices
        .iter()
        .copied()
        .filter(|&i| {
            packets[i]
                .tcp_segment
                .as_ref()
                .is_some_and(|s| s.declared != 0)
        })
        .collect();
    let Some(anchor_index) = syn.or_else(|| data_indices.first().copied()) else {
        return out;
    };
    let anchor = payload_start(&packets[anchor_index]);
    // For a midstream capture, start at the earliest observed payload within
    // the bounded signed sequence window, not an invented SYN position.
    let mut origin = 0i64;
    if syn.is_none() {
        for &i in &data_indices {
            let offset = relative(payload_start(&packets[i]), anchor);
            if offset < -(MAX_DIRECTION_SPAN as i64) || offset > MAX_DIRECTION_SPAN as i64 {
                out.limited = true;
            } else {
                origin = origin.min(offset);
            }
        }
    }
    let cap = MAX_DIRECTION_SPAN.min(*budget);
    let mut span = 0usize;
    for &i in &data_indices {
        let p = &packets[i];
        let s = p.tcp_segment.as_ref().expect("grouped data");
        let start = relative(payload_start(p), anchor) - origin;
        if start < 0 || start >= cap as i64 {
            out.limited = true;
            continue;
        }
        let end = start as usize + s.declared;
        if end > cap {
            out.limited = true;
        }
        span = span.max(end.min(cap));
    }
    *budget -= span;
    let mut data = vec![0u8; span];
    // 0 = missing, 1 = observed, 2 = conflicting (do not display a chosen byte).
    let mut state = vec![0u8; span];
    for i in data_indices {
        let p = &packets[i];
        let s = p.tcp_segment.as_ref().expect("grouped data");
        let start = relative(payload_start(p), anchor) - origin;
        if start < 0 || start >= span as i64 {
            continue;
        }
        let start = start as usize;
        for (pos, &byte) in s.data.iter().take(span - start).enumerate() {
            let at = start + pos;
            match state[at] {
                0 => {
                    data[at] = byte;
                    state[at] = 1;
                }
                1 if data[at] == byte => out.duplicate_bytes += 1,
                1 => state[at] = 2,
                _ => {}
            }
        }
    }
    out.observed_bytes = state.iter().filter(|&&s| s == 1).count();
    out.conflict_bytes = state.iter().filter(|&&s| s == 2).count();
    out.gap_bytes = state.iter().filter(|&&s| s == 0).count();
    let mut pos = 0;
    while pos < span {
        if out.ranges.len() == MAX_RANGES {
            out.limited = true;
            break;
        }
        let status = state[pos];
        let start = pos;
        while pos < span && state[pos] == status {
            pos += 1;
        }
        let kind = match status {
            1 => "data",
            2 => "conflict",
            _ => "gap",
        };
        out.ranges.push(Range {
            offset: start,
            length: pos - start,
            kind,
            bytes: if status == 1 {
                data[start..pos].to_vec()
            } else {
                Vec::new()
            },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(seq: u32, flags: u8, data: &[u8], declared: usize) -> Packet {
        Packet {
            number: 1,
            timestamp: None,
            section: 1,
            interface: 0,
            link_type: 1,
            captured_length: data.len(),
            original_length: declared as u32,
            protocol: "TCP",
            source: Some("192.0.2.1".into()),
            destination: Some("192.0.2.2".into()),
            source_port: Some(1234),
            destination_port: Some(9507),
            tcp_flags: Some(flags),
            decode_state: "decoded",
            preview: vec![],
            stream_id: None,
            tcp_segment: Some(Segment {
                seq,
                declared,
                data: data.to_vec(),
            }),
        }
    }
    #[test]
    fn reorders_wraps_and_deduplicates() {
        let mut p = vec![
            packet(u32::MAX - 2, 2, b"", 0),
            packet(1, 16, b"de", 2),
            packet(u32::MAX - 1, 16, b"abc", 3),
            packet(u32::MAX - 1, 16, b"abc", 3),
        ];
        let r = reconstruct(&mut p);
        let d = &r.streams[0].a_to_b;
        assert_eq!(d.ranges[0].bytes, b"abcde");
        assert_eq!(d.duplicate_bytes, 3);
        assert_eq!(d.gap_bytes, 0);
        assert!(p.iter().all(|p| p.stream_id == Some(1)));
    }
    #[test]
    fn missing_and_conflicting_bytes_are_not_fabricated() {
        let mut p = vec![
            packet(100, 2, b"", 0),
            packet(101, 16, b"ab", 4),
            packet(102, 16, b"X", 1),
            packet(105, 16, b"z", 1),
        ];
        let r = reconstruct(&mut p);
        let d = &r.streams[0].a_to_b;
        assert_eq!(d.observed_bytes, 2);
        assert_eq!(d.conflict_bytes, 1);
        assert_eq!(d.gap_bytes, 2);
        assert_eq!(
            d.ranges.iter().map(|r| r.kind).collect::<Vec<_>>(),
            ["data", "conflict", "gap", "data"]
        );
        assert!(d.ranges[1].bytes.is_empty());
    }
    #[test]
    fn isolates_interfaces_directions_and_new_syn() {
        let mut p = vec![
            packet(100, 2, b"", 0),
            packet(101, 16, b"a", 1),
            packet(200, 2, b"", 0),
        ];
        let mut reverse = packet(400, 18, b"", 0);
        std::mem::swap(&mut reverse.source, &mut reverse.destination);
        std::mem::swap(&mut reverse.source_port, &mut reverse.destination_port);
        p.push(reverse);
        let mut other = packet(201, 16, b"b", 1);
        other.interface = 1;
        p.push(other);
        let r = reconstruct(&mut p);
        assert_eq!(r.streams.len(), 3);
        assert!(r.streams[0].ambiguous);
        assert_eq!(r.streams[1].b_to_a.packets, 1);
        assert_eq!(p[4].stream_id, Some(3));
    }
    #[test]
    fn far_sequences_and_budget_are_bounded() {
        let mut p = vec![
            packet(100, 2, b"", 0),
            packet(101, 16, b"a", 1),
            packet(1_000_000, 16, b"b", 1),
        ];
        let r = reconstruct(&mut p);
        assert!(r.limited);
        assert_eq!(r.streams[0].a_to_b.ranges[0].bytes, b"a");
    }
}
