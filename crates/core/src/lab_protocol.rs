//! Offline laboratory framing evidence, not a clinical message validator.
use crate::tcp_stream::{Direction, Range};
use crate::ErrorDto;
use serde::{Deserialize, Serialize};

const MAX_EVENTS: usize = 128;
const MAX_SEGMENTS: usize = 64;
const MAX_FIELDS: usize = 64;
const MAX_FIELD_BYTES: usize = 256;
const MAX_DETAIL_FIELDS: usize = 2048;
const MAX_SPAN: usize = 32 * 1024;
const MAX_RANGES: usize = 128;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub name: String,
    pub fields: Vec<Field>,
    pub limited: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub number: usize,
    pub value: String,
    pub limited: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub protocol: &'static str,
    pub kind: &'static str,
    pub offset: usize,
    pub length: usize,
    pub state: &'static str,
    pub message_type: Option<String>,
    pub control_id: Option<String>,
    pub ack_code: Option<String>,
    pub ack_id: Option<String>,
    pub frame_number: Option<u8>,
    pub terminator: Option<&'static str>,
    pub checksum_expected: Option<String>,
    pub checksum_observed: Option<String>,
    pub astm_payload_preview: Option<String>,
    pub segments: Vec<Segment>,
    pub detail_limited: bool,
}
impl Event {
    fn new(
        protocol: &'static str,
        kind: &'static str,
        offset: usize,
        length: usize,
        state: &'static str,
    ) -> Self {
        Self {
            protocol,
            kind,
            offset,
            length,
            state,
            message_type: None,
            control_id: None,
            ack_code: None,
            ack_id: None,
            frame_number: None,
            terminator: None,
            checksum_expected: None,
            checksum_observed: None,
            astm_payload_preview: None,
            segments: Vec::new(),
            detail_limited: false,
        }
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub events: Vec<Event>,
    pub limited: bool,
    pub discontinuities: usize,
}

// Render ASCII only, escape other bytes. No assumed patient-data encoding.
fn visible(bytes: &[u8]) -> (String, bool) {
    use std::fmt::Write;
    let mut text = String::new();
    for &b in bytes.iter().take(MAX_FIELD_BYTES) {
        if (32..=126).contains(&b) && b != b'\\' {
            text.push(char::from(b));
        } else {
            let _ = write!(text, "\\x{b:02X}");
        }
    }
    (text, bytes.len() > MAX_FIELD_BYTES)
}

fn valid_name(b: &[u8]) -> bool {
    b.len() == 3
        && b.iter()
            .all(|v| v.is_ascii_uppercase() || v.is_ascii_digit())
}
fn field(number: usize, bytes: &[u8]) -> Field {
    let (value, limited) = visible(bytes);
    Field {
        number,
        value,
        limited,
    }
}

fn hl7(event: &mut Event, bytes: &[u8], budget: &mut usize) {
    if bytes.len() < 8 || !bytes.starts_with(b"MSH") {
        event.state = "invalid_header";
        return;
    }
    let sep = bytes[3];
    if !(33..=126).contains(&sep) || sep.is_ascii_alphanumeric() {
        event.state = "invalid_header";
        return;
    }
    let mut rows = bytes.split(|&v| v == b'\r').filter(|v| !v.is_empty());
    for (index, row) in rows.by_ref().take(MAX_SEGMENTS).enumerate() {
        if row.len() < 4 || !valid_name(&row[..3]) || row[3] != sep {
            event.state = "invalid_segment";
            continue;
        }
        let name = String::from_utf8_lossy(&row[..3]).into_owned();
        let msh = name == "MSH";
        let mut segment = Segment {
            name,
            fields: Vec::new(),
            limited: false,
        };
        if *budget == 0 {
            event.detail_limited = true;
            break;
        }
        if msh {
            segment.fields.push(field(1, &[sep]));
            *budget -= 1;
        }
        let mut parts = row[4..].split(|&v| v == sep);
        for (i, value) in parts
            .by_ref()
            .take((MAX_FIELDS - if msh { 1 } else { 0 }).min(*budget))
            .enumerate()
        {
            let number = i + if msh { 2 } else { 1 };
            // MSH-2 must be present; header summaries are bounded too.
            if index == 0 && msh && number == 2 && !(4..=5).contains(&value.len()) {
                event.state = "invalid_header";
            }
            let f = field(number, value);
            segment.limited |= f.limited;
            if !f.limited && !f.value.is_empty() {
                match (segment.name.as_str(), number) {
                    ("MSH", 9) if index == 0 => event.message_type = Some(f.value.clone()),
                    ("MSH", 10) if index == 0 => event.control_id = Some(f.value.clone()),
                    ("MSA", 1) if event.ack_code.is_none() => {
                        event.ack_code = Some(f.value.clone())
                    }
                    ("MSA", 2) if event.ack_id.is_none() => event.ack_id = Some(f.value.clone()),
                    _ => {}
                }
            }
            segment.fields.push(f);
            *budget -= 1;
        }
        if parts.next().is_some() {
            segment.limited = true;
        }
        event.detail_limited |= segment.limited;
        event.segments.push(segment);
    }
    if rows.next().is_some() {
        event.detail_limited = true;
    }
    if (event.message_type.is_none() || event.control_id.is_none()) && event.state == "complete" {
        event.state = "missing_header_fields";
    }
}

fn hex_digit(v: u8) -> Option<u8> {
    match v {
        b'0'..=b'9' => Some(v - b'0'),
        b'A'..=b'F' => Some(v - b'A' + 10),
        b'a'..=b'f' => Some(v - b'a' + 10),
        _ => None,
    }
}

fn scan(range: &Range, result: &mut Analysis, budget: &mut usize) {
    let bytes = &range.bytes;
    let mut i = 0;
    while i < bytes.len() {
        if result.events.len() == MAX_EVENTS {
            result.limited = true;
            return;
        }
        match bytes[i] {
            0x0b => {
                let start = i;
                i += 1;
                // Do not swallow a second start marker or a gap as part of a frame.
                while i < bytes.len() && !matches!(bytes[i], 0x0b | 0x1c) {
                    i += 1;
                }
                if bytes.get(i) == Some(&0x1c) && bytes.get(i + 1) == Some(&0x0d) {
                    let mut e = Event::new(
                        "HL7",
                        "mllp",
                        range.offset + start,
                        i + 2 - start,
                        "complete",
                    );
                    hl7(&mut e, &bytes[start + 1..i], budget);
                    result.events.push(e);
                    i += 2;
                } else {
                    result.events.push(Event::new(
                        "HL7",
                        "mllp",
                        range.offset + start,
                        i - start,
                        "incomplete",
                    ));
                    if bytes.get(i) == Some(&0x1c) {
                        i += 1;
                    }
                }
            }
            0x02 => {
                let start = i;
                i += 1;
                while i < bytes.len() && !matches!(bytes[i], 0x02 | 0x03 | 0x17 | 0x0b) {
                    i += 1;
                }
                if !matches!(bytes.get(i), Some(0x03 | 0x17)) {
                    result.events.push(Event::new(
                        "ASTM",
                        "frame",
                        range.offset + start,
                        i - start,
                        "incomplete",
                    ));
                    continue;
                }
                let end = i;
                let complete = bytes
                    .get(end + 1..end + 5)
                    .is_some_and(|v| v[2..] == [0x0d, 0x0a]);
                if !complete {
                    result.events.push(Event::new(
                        "ASTM",
                        "frame",
                        range.offset + start,
                        end + 1 - start,
                        "invalid_trailer",
                    ));
                    i += 1;
                    continue;
                }
                let mut e = Event::new(
                    "ASTM",
                    "frame",
                    range.offset + start,
                    end + 5 - start,
                    "complete",
                );
                e.terminator = Some(if bytes[end] == 3 { "ETX" } else { "ETB" });
                if end > start + 1 && matches!(bytes[start + 1], b'0'..=b'7') {
                    e.frame_number = Some(bytes[start + 1] - b'0');
                }
                if e.frame_number.is_some() {
                    let (text, limited) = visible(&bytes[start + 2..end]);
                    e.astm_payload_preview = Some(text);
                    e.detail_limited = limited;
                }
                let sum = bytes[start + 1..=end]
                    .iter()
                    .fold(0u8, |a, &b| a.wrapping_add(b));
                e.checksum_expected = Some(format!("{sum:02X}"));
                let (hi, lo) = (hex_digit(bytes[end + 1]), hex_digit(bytes[end + 2]));
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    let observed = hi * 16 + lo;
                    e.checksum_observed = Some(format!("{observed:02X}"));
                    if observed != sum {
                        e.state = "checksum_mismatch";
                    }
                } else {
                    e.state = "invalid_checksum";
                }
                if e.frame_number.is_none() && e.state == "complete" {
                    e.state = "invalid_frame_number";
                }
                // Individual ASTM frames may contain fragments of records; no record
                // assembly or semantic interpretation in this first slice.
                result.events.push(e);
                i = end + 5;
            }
            v @ (0x04 | 0x05 | 0x06 | 0x15) => {
                let kind = match v {
                    4 => "EOT",
                    5 => "ENQ",
                    6 => "ACK",
                    _ => "NAK",
                };
                result.events.push(Event::new(
                    "ASTM",
                    kind,
                    range.offset + i,
                    1,
                    "control_candidate",
                ));
                i += 1;
            }
            _ => i += 1,
        }
    }
}

pub fn analyze(direction: &Direction) -> Analysis {
    let mut result = Analysis {
        limited: direction.limited,
        ..Analysis::default()
    };
    let mut budget = MAX_DETAIL_FIELDS;
    for range in &direction.ranges {
        if range.kind != "data" {
            result.discontinuities += 1;
            continue;
        }
        scan(range, &mut result, &mut budget);
        if result.events.len() == MAX_EVENTS {
            result.limited = true;
            break;
        }
    }
    result
}

// Only the selected reconstructed stream is analyzed on explicit request.
// Validate even though the normal UI obtains ranges from the trusted parser.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RangeKind {
    Data,
    Gap,
    Conflict,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InputRange {
    offset: usize,
    length: usize,
    kind: RangeKind,
    bytes: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InputDirection {
    limited: bool,
    ranges: Vec<InputRange>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    a_to_b: InputDirection,
    b_to_a: InputDirection,
}

fn validated(input: InputDirection) -> Result<Direction, ErrorDto> {
    if input.ranges.len() > MAX_RANGES {
        return Err(ErrorDto::validation("Too many protocol analysis ranges"));
    }
    let mut ranges = Vec::with_capacity(input.ranges.len());
    let mut previous_end = 0usize;
    for r in input.ranges {
        let end = r
            .offset
            .checked_add(r.length)
            .ok_or(ErrorDto::validation("Invalid range offset"))?;
        if r.offset != previous_end || r.length == 0 || end > MAX_SPAN {
            return Err(ErrorDto::validation(
                "Protocol ranges must be contiguous and within 32 KiB",
            ));
        }
        let kind = match r.kind {
            RangeKind::Data if r.bytes.len() == r.length => "data",
            RangeKind::Gap if r.bytes.is_empty() => "gap",
            RangeKind::Conflict if r.bytes.is_empty() => "conflict",
            _ => return Err(ErrorDto::validation("Invalid protocol range bytes")),
        };
        ranges.push(Range {
            offset: r.offset,
            length: r.length,
            kind,
            bytes: r.bytes,
        });
        previous_end = end;
    }
    Ok(Direction {
        packets: 0,
        syn_seen: false,
        observed_bytes: 0,
        duplicate_bytes: 0,
        conflict_bytes: 0,
        gap_bytes: 0,
        limited: input.limited,
        ranges,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AckCandidate {
    pub direction: &'static str,
    pub ack_offset: usize,
    pub ack_id: String,
    pub ack_code: Option<String>,
    pub candidate_offsets: Vec<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairAnalysis {
    pub a_to_b: Analysis,
    pub b_to_a: Analysis,
    pub acknowledgements: Vec<AckCandidate>,
}

fn candidates(acks: &Analysis, opposite: &Analysis, direction: &'static str) -> Vec<AckCandidate> {
    acks.events
        .iter()
        .filter(|e| e.protocol == "HL7" && e.state == "complete")
        .filter_map(|e| {
            let id = e.ack_id.as_ref()?;
            let offsets = opposite
                .events
                .iter()
                .filter(|other| {
                    other.protocol == "HL7"
                        && other.state == "complete"
                        && other.ack_id.is_none()
                        && other.control_id.as_ref() == Some(id)
                })
                .map(|other| other.offset)
                .collect();
            Some(AckCandidate {
                direction,
                ack_offset: e.offset,
                ack_id: id.clone(),
                ack_code: e.ack_code.clone(),
                candidate_offsets: offsets,
            })
        })
        .collect()
}

pub fn analyze_request(request: Request) -> Result<PairAnalysis, ErrorDto> {
    let a = analyze(&validated(request.a_to_b)?);
    let b = analyze(&validated(request.b_to_a)?);
    let mut acknowledgements = candidates(&a, &b, "a_to_b");
    acknowledgements.extend(candidates(&b, &a, "b_to_a"));
    Ok(PairAnalysis {
        a_to_b: a,
        b_to_a: b,
        acknowledgements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn direction(ranges: Vec<Range>) -> Direction {
        Direction {
            packets: 1,
            syn_seen: true,
            observed_bytes: 0,
            duplicate_bytes: 0,
            conflict_bytes: 0,
            gap_bytes: 0,
            limited: false,
            ranges,
        }
    }
    fn data(offset: usize, bytes: &[u8]) -> Range {
        Range {
            offset,
            length: bytes.len(),
            kind: "data",
            bytes: bytes.to_vec(),
        }
    }
    #[test]
    fn hl7_mllp_and_msh_field_numbering() {
        let bytes =
            b"\x0bMSH|^~\\&|LAB||LIS||20260101||ORU^R01|ID1|P|2.5\rOBX|1|NM|TEST||6.5\r\x1c\r";
        let r = analyze(&direction(vec![data(10, bytes)]));
        let e = &r.events[0];
        assert_eq!(e.state, "complete");
        assert_eq!(e.offset, 10);
        assert_eq!(e.message_type.as_deref(), Some("ORU^R01"));
        assert_eq!(e.control_id.as_deref(), Some("ID1"));
        assert_eq!(e.segments[0].fields[0].number, 1);
        assert_eq!(e.segments[1].fields[4].value, "6.5");
    }
    #[test]
    fn astm_checksum_and_control() {
        let mut bytes = b"\x05\x021H|TEST\r\x03".to_vec();
        let sum = bytes[2..].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes.extend_from_slice(format!("{sum:02X}\r\n").as_bytes());
        bytes.push(4);
        let r = analyze(&direction(vec![data(0, &bytes)]));
        assert_eq!(r.events[0].kind, "ENQ");
        assert_eq!(r.events[1].state, "complete");
        assert_eq!(r.events[1].frame_number, Some(1));
        assert_eq!(r.events[1].checksum_expected, r.events[1].checksum_observed);
        let n = bytes.len();
        bytes[n - 5] = if bytes[n - 5] == b'0' { b'1' } else { b'0' };
        assert_eq!(
            analyze(&direction(vec![data(0, &bytes)])).events[1].state,
            "checksum_mismatch"
        );
    }
    #[test]
    fn does_not_bridge_missing_ranges_and_resyncs() {
        let r = analyze(&direction(vec![
            data(0, b"\x0bMSH|^~\\&|LAB"),
            Range {
                offset: 13,
                length: 2,
                kind: "gap",
                bytes: vec![],
            },
            data(15, b"TAIL\x1c\r"),
        ]));
        assert_eq!(r.events.len(), 1);
        assert_eq!(r.events[0].state, "incomplete");
        assert_eq!(r.discontinuities, 1);
        let r = analyze(&direction(vec![data(0, b"\x02broken\x021X\x0300\r\n")]));
        assert_eq!(r.events.len(), 2);
        assert_eq!(r.events[0].state, "incomplete");
    }
    #[test]
    fn request_range_validation_and_ack_candidates() {
        let message = b"\x0bMSH|^~\\&|LAB||LIS||20260101||ORU^R01|ID1|P|2.5\r\x1c\r";
        let ack = b"\x0bMSH|^~\\&|LIS||LAB||20260101||ACK|ACK1|P|2.5\rMSA|AA|ID1\r\x1c\r";
        let a = analyze(&direction(vec![data(0, message), data(200, message)]));
        let b = analyze(&direction(vec![data(0, ack)]));
        let found = candidates(&b, &a, "b_to_a");
        assert_eq!(found[0].candidate_offsets, vec![0, 200]);
        assert_eq!(found[0].ack_code.as_deref(), Some("AA"));
        assert!(validated(InputDirection {
            limited: false,
            ranges: vec![InputRange {
                offset: 1,
                length: 1,
                kind: RangeKind::Data,
                bytes: vec![5]
            }]
        })
        .is_err());
        assert!(validated(InputDirection {
            limited: false,
            ranges: vec![InputRange {
                offset: 0,
                length: 1,
                kind: RangeKind::Gap,
                bytes: vec![5]
            }]
        })
        .is_err());
    }
    #[test]
    fn event_count_is_bounded() {
        let r = analyze(&direction(vec![data(0, &[5; 200])]));
        assert_eq!(r.events.len(), MAX_EVENTS);
        assert!(r.limited);
    }
}
