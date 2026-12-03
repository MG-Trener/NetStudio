//! Explicit opt-in classic WHOIS, independent from RDAP. No arbitrary host
//! or port, no untrusted referral following, no raw response persistence.
use crate::AppState;
use netstudio_core::{
    rdap::Target,
    whois::{self, Summary, IANA, MAX_RESPONSE},
    ErrorDto,
};
use netstudio_storage::CacheEntry;
use serde::Serialize;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::State;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

#[derive(Default)]
pub struct WhoisState(tokio::sync::Mutex<Option<Instant>>);
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    target: String,
    status: &'static str,
    source: Option<String>,
    fetched_at: Option<i64>,
    expires_at: Option<i64>,
    summary: Option<Summary>,
}
fn fail(code: &'static str, message: &'static str) -> ErrorDto {
    ErrorDto {
        code,
        message,
        retryable: true,
    }
}
fn now() -> Result<i64, ErrorDto> {
    let v = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| fail("clock", "Invalid system clock"))?;
    i64::try_from(v.as_secs()).map_err(|_| fail("clock", "Invalid system clock"))
}
fn result(target: &Target) -> Response {
    Response {
        target: target.key(),
        status: "no_data",
        source: None,
        fetched_at: None,
        expires_at: None,
        summary: None,
    }
}
fn key(target: &Target) -> String {
    format!("whois:{}", target.key())
}
async fn request(target: &Target, host: &'static str) -> Result<String, ErrorDto> {
    tokio::time::timeout(Duration::from_secs(7), async {
        let mut addrs = tokio::net::lookup_host((host, 43))
            .await
            .map_err(|_| fail("network", "WHOIS DNS failed"))?;
        // Connect by inspected IP, never resolve again at connect. Refuse
        // mixed public/private answers; limit the number of resolved addresses.
        let mut resolved = Vec::new();
        for addr in addrs.by_ref().take(17) {
            if Target::Ip(addr.ip()).local_only() {
                return Err(fail("validation", "Unsafe WHOIS server address"));
            }
            resolved.push(addr);
        }
        if resolved.is_empty() || resolved.len() > 16 {
            return Err(fail("network", "Invalid WHOIS DNS answer"));
        }
        let mut stream = TcpStream::connect(resolved.as_slice())
            .await
            .map_err(|_| fail("network", "WHOIS connection failed"))?;
        stream
            .write_all(whois::query(target, host).as_bytes())
            .await
            .map_err(|_| fail("network", "WHOIS write failed"))?;
        let mut data = Vec::new();
        stream
            .take(MAX_RESPONSE as u64 + 1)
            .read_to_end(&mut data)
            .await
            .map_err(|_| fail("network", "WHOIS read failed"))?;
        if data.len() > MAX_RESPONSE {
            return Err(fail("output_limit", "WHOIS response too large"));
        }
        // Do not silently misdecode legacy encodings.
        String::from_utf8(data).map_err(|_| fail("invalid_output", "WHOIS response is not UTF-8"))
    })
    .await
    .map_err(|_| fail("timeout", "WHOIS query timed out"))?
}
async fn store_summary(
    app: &AppState,
    target: &Target,
    source: String,
    summary: Summary,
    status: &'static str,
) -> Result<Response, ErrorDto> {
    let fetched = now()?;
    let expiry = if status == "imported" {
        fetched
    } else {
        fetched + 86400
    };
    let entry = CacheEntry {
        response: serde_json::to_string(&summary).map_err(|_| ErrorDto::storage())?,
        source: source.clone(),
        fetched_at: fetched,
        expires_at: expiry,
    };
    let store = app.store.clone();
    let k = key(target);
    tokio::task::spawn_blocking(move || store.rdap_put(&k, &entry))
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())?;
    Ok(Response {
        target: target.key(),
        status,
        source: Some(source),
        fetched_at: Some(fetched),
        expires_at: Some(expiry),
        summary: Some(summary),
    })
}
#[tauri::command]
pub async fn whois_lookup(
    target: String,
    online: bool,
    app: State<'_, AppState>,
    state: State<'_, WhoisState>,
) -> Result<Response, ErrorDto> {
    let target = Target::parse(&target)
        .ok_or(ErrorDto::validation("Enter an IP address or ASCII domain"))?;
    let mut out = result(&target);
    if target.local_only() {
        out.status = "local_only";
        return Ok(out);
    }
    if !online {
        let store = app.store.clone();
        let k = key(&target);
        let cached = tokio::task::spawn_blocking(move || store.rdap_get(&k))
            .await
            .map_err(|_| ErrorDto::storage())?
            .map_err(|_| ErrorDto::storage())?;
        if let Some(e) = cached {
            out.status = if e.expires_at <= now()? {
                "stale"
            } else {
                "cached"
            };
            out.source = Some(e.source);
            out.fetched_at = Some(e.fetched_at);
            out.expires_at = Some(e.expires_at);
            out.summary = Some(serde_json::from_str(&e.response).map_err(|_| ErrorDto::storage())?);
        }
        return Ok(out);
    }
    let mut gate = state
        .0
        .try_lock()
        .map_err(|_| fail("conflict", "WHOIS already active"))?;
    if gate.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
        return Err(fail(
            "rate_limit",
            "WHOIS requests limited to one per five seconds",
        ));
    }
    *gate = Some(Instant::now());
    let discovery = request(&target, IANA).await?;
    let Some(host) = whois::referral(&discovery) else {
        out.status = "no_supported_registry";
        out.source = Some(IANA.into());
        return Ok(out);
    };
    let raw = request(&target, host).await?;
    let Some(summary) = whois::summarize(&raw) else {
        out.status = "no_parsed_data";
        out.source = Some(host.into());
        return Ok(out);
    };
    store_summary(
        &app,
        &target,
        format!("{host}:43 (via {IANA})"),
        summary,
        "online",
    )
    .await
}
#[tauri::command]
pub async fn whois_import(
    target: String,
    raw: String,
    app: State<'_, AppState>,
    state: State<'_, WhoisState>,
) -> Result<Response, ErrorDto> {
    let _gate = state
        .0
        .try_lock()
        .map_err(|_| fail("conflict", "WHOIS already active"))?;
    let target = Target::parse(&target)
        .filter(|t| !t.local_only())
        .ok_or(ErrorDto::validation("Enter a public IP or domain"))?;
    let summary = whois::summarize(&raw).ok_or(ErrorDto::validation(
        "No supported WHOIS fields or import exceeds 256 KiB",
    ))?;
    // Imported content is unverified and must never appear as fresh live data.
    store_summary(
        &app,
        &target,
        "manual import (unverified)".into(),
        summary,
        "imported",
    )
    .await
}
