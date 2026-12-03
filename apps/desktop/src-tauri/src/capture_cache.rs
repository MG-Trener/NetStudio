//! One volatile offline capture; bounded page responses, no disk persistence.
use netstudio_core::{
    capture::{Capture, Packet},
    ErrorDto,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Mutex;

const PAGE_SIZE: usize = 100;
pub(super) type CaptureCache = Mutex<Option<(String, Capture)>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    id: String,
    format: &'static str,
    file_bytes: usize,
    parsed_bytes: usize,
    limited: bool,
    skipped_packet_blocks: usize,
    packet_count: usize,
    protocols: Vec<&'static str>,
    tcp_streams: Value,
}

fn unavailable() -> ErrorDto {
    ErrorDto {
        code: "conflict",
        message: "Capture closed or replaced",
        retryable: true,
    }
}

pub(super) fn clear(cache: &CaptureCache) -> Result<(), ErrorDto> {
    *cache.lock().map_err(|_| unavailable())? = None;
    Ok(())
}

pub(super) fn replace(cache: &CaptureCache, capture: Capture) -> Result<Summary, ErrorDto> {
    let id = uuid::Uuid::new_v4().to_string();
    let mut protocols: Vec<_> = capture.packets.iter().map(|p| p.protocol).collect();
    protocols.sort_unstable();
    protocols.dedup();
    // Stream list contains identifiers only. Payload/ranges are returned on selection.
    let streams: Vec<_> = capture
        .tcp_streams
        .streams
        .iter()
        .map(|s| {
            json!({
                "id": s.id, "section": s.section, "interface": s.interface,
                "endpointA": s.endpoint_a, "endpointB": s.endpoint_b
            })
        })
        .collect();
    let summary = Summary {
        id: id.clone(),
        format: capture.format,
        file_bytes: capture.file_bytes,
        parsed_bytes: capture.parsed_bytes,
        limited: capture.limited,
        skipped_packet_blocks: capture.skipped_packet_blocks,
        packet_count: capture.packets.len(),
        protocols,
        tcp_streams: json!({
            "limited": capture.tcp_streams.limited,
            "skippedTcpPackets": capture.tcp_streams.skipped_tcp_packets,
            "streams": streams
        }),
    };
    *cache.lock().map_err(|_| unavailable())? = Some((id, capture));
    Ok(summary)
}

fn matches(p: &Packet, protocol: &str, q: &str) -> bool {
    if !protocol.is_empty() && p.protocol != protocol {
        return false;
    }
    if q.is_empty() {
        return true;
    }
    p.number.to_string().contains(q)
        || p.protocol.to_ascii_lowercase().contains(q)
        || p.source
            .as_ref()
            .is_some_and(|s| s.to_ascii_lowercase().contains(q))
        || p.destination
            .as_ref()
            .is_some_and(|s| s.to_ascii_lowercase().contains(q))
        || p.source_port.is_some_and(|n| n.to_string().contains(q))
        || p.destination_port
            .is_some_and(|n| n.to_string().contains(q))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    id: String,
    page: usize,
    page_count: usize,
    matching: usize,
    rows: Vec<Value>,
}

pub(super) fn page(
    cache: &CaptureCache,
    id: &str,
    requested: usize,
    protocol: &str,
    query: &str,
) -> Result<Page, ErrorDto> {
    if id.len() > 36 || protocol.len() > 32 || query.len() > 512 {
        return Err(ErrorDto::validation("Invalid capture filter"));
    }
    let guard = cache.lock().map_err(|_| unavailable())?;
    let (_, capture) = guard
        .as_ref()
        .filter(|(key, _)| key == id)
        .ok_or_else(unavailable)?;
    let q = query.trim().to_ascii_lowercase();
    let count = capture
        .packets
        .iter()
        .filter(|p| matches(p, protocol, &q))
        .count();
    let page_count = count.div_ceil(PAGE_SIZE).max(1);
    let page = requested.min(page_count - 1);
    let rows = capture.packets.iter().filter(|p| matches(p, protocol, &q))
        .skip(page * PAGE_SIZE).take(PAGE_SIZE).map(|p| json!({
        "number":p.number, "timestamp":p.timestamp, "section":p.section,
        "interface":p.interface,"linkType":p.link_type,"capturedLength":p.captured_length,
        "originalLength":p.original_length,"protocol":p.protocol,"source":p.source,
        "destination":p.destination,"sourcePort":p.source_port,"destinationPort":p.destination_port,
        "tcpFlags":p.tcp_flags,"streamId":p.stream_id,"decodeState":p.decode_state
    })).collect();
    Ok(Page {
        id: id.to_owned(),
        page,
        page_count,
        matching: count,
        rows,
    })
}

pub(super) fn packet(cache: &CaptureCache, id: &str, number: usize) -> Result<Value, ErrorDto> {
    let guard = cache.lock().map_err(|_| unavailable())?;
    let (_, capture) = guard
        .as_ref()
        .filter(|(key, _)| key == id)
        .ok_or_else(unavailable)?;
    let packet = number
        .checked_sub(1)
        .and_then(|i| capture.packets.get(i))
        .filter(|p| p.number == number)
        .ok_or_else(|| ErrorDto::validation("Unknown packet number"))?;
    serde_json::to_value(packet).map_err(|_| unavailable())
}

pub(super) fn stream(cache: &CaptureCache, id: &str, number: usize) -> Result<Value, ErrorDto> {
    let guard = cache.lock().map_err(|_| unavailable())?;
    let (_, capture) = guard
        .as_ref()
        .filter(|(key, _)| key == id)
        .ok_or_else(unavailable)?;
    let stream = capture
        .tcp_streams
        .streams
        .iter()
        .find(|s| s.id == number)
        .ok_or_else(|| ErrorDto::validation("Unknown TCP stream"))?;
    serde_json::to_value(stream).map_err(|_| unavailable())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_exclude_payload_and_old_identifiers_are_rejected() {
        let mut bytes = vec![0xd4, 0xc3, 0xb2, 0xa1, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        bytes.extend_from_slice(&65535u32.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        for _ in 0..205 {
            bytes.extend_from_slice(&[0; 16]);
        }
        let cache = Mutex::new(None);
        let first = replace(&cache, netstudio_core::capture::parse(&bytes).unwrap()).unwrap();
        let last = page(&cache, &first.id, usize::MAX, "", "").unwrap();
        assert_eq!(last.matching, 205);
        assert_eq!(last.page, 2);
        assert_eq!(last.rows.len(), 5);
        assert!(last.rows[0].get("preview").is_none());
        assert!(packet(&cache, &first.id, 1)
            .unwrap()
            .get("preview")
            .is_some());
        assert_eq!(page(&cache, &first.id, 0, "UDP", "").unwrap().matching, 0);
        let second = replace(&cache, netstudio_core::capture::parse(&bytes).unwrap()).unwrap();
        assert_ne!(first.id, second.id);
        assert!(packet(&cache, &first.id, 1).is_err());
        clear(&cache).unwrap();
        assert!(page(&cache, &second.id, 0, "", "").is_err());
    }
}
