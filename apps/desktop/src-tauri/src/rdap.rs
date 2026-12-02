use crate::AppState;
use netstudio_core::{rdap::Target, ErrorDto};
use netstudio_storage::CacheEntry;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::State;

const LIMIT: usize = 2 * 1024 * 1024;
const TTL: i64 = 86400;

#[derive(Default)]
pub struct RdapState(tokio::sync::Mutex<Option<Instant>>);

#[derive(Deserialize)]
struct Bootstrap {
    services: Vec<(Vec<String>, Vec<String>)>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    handle: Option<String>,
    name: Option<String>,
    object_class: Option<String>,
    country: Option<String>,
    start_address: Option<String>,
    end_address: Option<String>,
    domain: Option<String>,
    status: Vec<String>,
    registration: Option<String>,
    expiration: Option<String>,
    last_changed: Option<String>,
    #[serde(default)]
    nameservers: Vec<String>,
}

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

fn failure(code: &'static str, message: &'static str) -> ErrorDto {
    ErrorDto {
        code,
        message,
        retryable: true,
    }
}

fn now() -> Result<i64, ErrorDto> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| failure("clock", "Invalid system clock"))?
        .as_secs();
    i64::try_from(seconds).map_err(|_| failure("clock", "Invalid system clock"))
}

fn safe_base(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    let host = url.domain()?;
    if url.scheme() != "https"
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.path().ends_with('/')
        || Target::parse(host)?.local_only()
    {
        return None;
    }
    Some(url)
}

fn bootstrap_url_text(target: &Target) -> String {
    format!("https://data.iana.org/rdap/{}.json", target.registry())
}

fn endpoint(bootstrap: &Bootstrap, target: &Target) -> Option<Url> {
    let mut best = None;
    let mut length = 0;
    for (entries, urls) in &bootstrap.services {
        for entry in entries {
            if let Some(score) = target.match_length(entry) {
                if best.is_none() || score > length {
                    if let Some(base) = urls.iter().find_map(|url| safe_base(url)) {
                        best = Some(base);
                        length = score;
                    }
                }
            }
        }
    }
    let base = best?;
    let kind = match target {
        Target::Ip(_) => "ip",
        Target::Domain(_) => "domain",
    };
    base.join(&format!("{kind}/{}", target.key())).ok()
}

// KazNIC publishes this HTTPS service independently of the IANA bootstrap.
// https://www.nic.kz/ru/news/announc-20-01-2026
fn registry_fallback(target: &Target) -> Option<Url> {
    match target {
        Target::Domain(name) if name.ends_with(".kz") => safe_base("https://rdap.nic.kz/")?
            .join(&format!("domain/{name}"))
            .ok(),
        _ => None,
    }
}

async fn fetch(client: &Client, url: Url) -> Result<Vec<u8>, ErrorDto> {
    let mut response = client
        .get(url)
        .header("Accept", "application/rdap+json, application/json")
        .send()
        .await
        .map_err(|_| failure("network", "HTTPS request failed"))?;
    if !response.status().is_success() {
        return Err(failure(
            "http_status",
            "RDAP service returned a non-success status (redirects disabled)",
        ));
    }
    if response.content_length().is_some_and(|n| n > LIMIT as u64) {
        return Err(failure("output_limit", "RDAP response too large"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| failure("network", "HTTPS response failed"))?
    {
        if chunk.len() > LIMIT - bytes.len() {
            return Err(failure("output_limit", "RDAP response too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn safe_text(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    Some(text.chars().filter(|c| !c.is_control()).take(512).collect())
}

fn event_date(value: &Value, action: &str) -> Option<String> {
    value["events"]
        .as_array()?
        .iter()
        .find(|event| event["eventAction"].as_str() == Some(action))
        .and_then(|event| safe_text(&event["eventDate"]))
}

fn summary(value: &Value) -> Result<Summary, ErrorDto> {
    let object_class = safe_text(&value["objectClassName"]);
    if !matches!(object_class.as_deref(), Some("ip network" | "domain")) {
        return Err(failure("invalid_output", "Unexpected RDAP object"));
    }
    Ok(Summary {
        handle: safe_text(&value["handle"]),
        name: safe_text(&value["name"]),
        object_class,
        country: safe_text(&value["country"]),
        start_address: safe_text(&value["startAddress"]),
        end_address: safe_text(&value["endAddress"]),
        domain: safe_text(&value["ldhName"]),
        status: value["status"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(safe_text)
            .take(32)
            .collect(),
        registration: event_date(value, "registration"),
        expiration: event_date(value, "expiration"),
        last_changed: event_date(value, "last changed"),
        nameservers: value["nameservers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|server| safe_text(&server["ldhName"]))
            .take(32)
            .collect(),
    })
}

#[tauri::command]
pub async fn rdap_lookup(
    target: String,
    online: bool,
    app: State<'_, AppState>,
    state: State<'_, RdapState>,
) -> Result<Response, ErrorDto> {
    let target = Target::parse(&target)
        .ok_or(ErrorDto::validation("Enter an IP address or ASCII domain"))?;
    let key = target.key();
    let mut result = Response {
        target: key.clone(),
        status: "no_data",
        source: None,
        fetched_at: None,
        expires_at: None,
        summary: None,
    };
    if target.local_only() {
        result.status = "local_only";
        return Ok(result);
    }
    let store = app.store.clone();
    if !online {
        let cached = tokio::task::spawn_blocking(move || store.rdap_get(&key))
            .await
            .map_err(|_| ErrorDto::storage())?
            .map_err(|_| ErrorDto::storage())?;
        if let Some(entry) = cached {
            result.status = if entry.expires_at <= now()? {
                "stale"
            } else {
                "cached"
            };
            result.source = Some(entry.source);
            result.fetched_at = Some(entry.fetched_at);
            result.expires_at = Some(entry.expires_at);
            result.summary =
                Some(serde_json::from_str(&entry.response).map_err(|_| ErrorDto::storage())?);
        }
        return Ok(result);
    }
    let mut last = state
        .0
        .try_lock()
        .map_err(|_| failure("conflict", "RDAP request already active"))?;
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
        return Err(failure(
            "rate_limit",
            "RDAP requests are limited to one per five seconds",
        ));
    }
    *last = Some(Instant::now());
    let client = Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .user_agent("NetStudio/0.1")
        .build()
        .map_err(|_| failure("network", "Unable to initialize HTTPS client"))?;
    let bootstrap_url = Url::parse(&bootstrap_url_text(&target))
        .map_err(|_| failure("internal", "Invalid registry URL"))?;
    let bytes = fetch(&client, bootstrap_url).await?;
    let bootstrap: Bootstrap = serde_json::from_slice(&bytes)
        .map_err(|_| failure("invalid_output", "Invalid IANA registry"))?;
    let Some(url) = endpoint(&bootstrap, &target).or_else(|| registry_fallback(&target)) else {
        result.status = "no_rdap_service";
        result.source = Some(bootstrap_url_text(&target));
        return Ok(result);
    };
    let source = url.to_string();
    let bytes = fetch(&client, url).await?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| failure("invalid_output", "Invalid RDAP JSON"))?;
    let data = summary(&value)?;
    let fetched_at = now()?;
    let expires_at = fetched_at + TTL;
    let entry = CacheEntry {
        response: serde_json::to_string(&data).map_err(|_| ErrorDto::storage())?,
        source: source.clone(),
        fetched_at,
        expires_at,
    };
    tokio::task::spawn_blocking(move || store.rdap_put(&key, &entry))
        .await
        .map_err(|_| ErrorDto::storage())?
        .map_err(|_| ErrorDto::storage())?;
    result.status = "online";
    result.source = Some(source);
    result.fetched_at = Some(fetched_at);
    result.expires_at = Some(expires_at);
    result.summary = Some(data);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longest_bootstrap_match_and_no_unsafe_urls() {
        let data: Bootstrap = serde_json::from_str(r#"{"services":[[["8.0.0.0/8"],["https://rdap.example.net.invalid/","https://rdap.arin.net/registry/"]],[["8.8.8.0/24"],["http://rdap.arin.net/","https://rdap.ripe.net/"]]]}"#).unwrap();
        let target = Target::parse("8.8.8.8").unwrap();
        assert_eq!(
            endpoint(&data, &target).unwrap().as_str(),
            "https://rdap.ripe.net/ip/8.8.8.8"
        );
        for url in [
            "http://rdap.arin.net/",
            "https://127.0.0.1/",
            "https://user@rdap.arin.net/",
            "https://rdap.arin.net:8443/",
            "https://rdap.arin.net/?x=y",
        ] {
            assert!(safe_base(url).is_none());
        }
    }

    #[test]
    fn kaznic_fallback_is_limited_to_kz() {
        let target = Target::parse("sample.kz").unwrap();
        assert_eq!(
            registry_fallback(&target).unwrap().as_str(),
            "https://rdap.nic.kz/domain/sample.kz"
        );
        for target in ["sample.com", "sample.kz.com", "8.8.8.8"] {
            assert!(registry_fallback(&Target::parse(target).unwrap()).is_none());
        }
    }

    #[test]
    fn domain_dates_and_nameservers_are_optional_and_old_cache_is_readable() {
        let value = serde_json::json!({
            "objectClassName": "domain",
            "ldhName": "SAMPLE.KZ",
            "events": [
                {"eventAction": "registration", "eventDate": "2025-01-01T00:00:00Z"},
                {"eventAction": "expiration", "eventDate": "2027-01-01T00:00:00Z"}
            ],
            "nameservers": [{"ldhName": "NS1.EXAMPLE.NET"}]
        });
        let result = summary(&value).unwrap();
        assert_eq!(result.registration.as_deref(), Some("2025-01-01T00:00:00Z"));
        assert_eq!(result.expiration.as_deref(), Some("2027-01-01T00:00:00Z"));
        assert_eq!(result.nameservers, ["NS1.EXAMPLE.NET"]);
        let old: Summary = serde_json::from_str(r#"{"handle":null,"name":null,"objectClass":"domain","country":null,"startAddress":null,"endAddress":null,"domain":"SAMPLE.KZ","status":[]}"#).unwrap();
        assert!(old.registration.is_none());
        assert!(old.nameservers.is_empty());
    }

    #[test]
    fn cache_summary_excludes_contacts_and_links() {
        let value = serde_json::json!({"objectClassName":"ip network","name":"TEST","entities":[{"vcardArray":["private"]}],"links":[{"href":"https://example.org"}]});
        let encoded = serde_json::to_string(&summary(&value).unwrap()).unwrap();
        assert!(encoded.contains("TEST"));
        assert!(!encoded.contains("private"));
        assert!(!encoded.contains("example.org"));
        assert!(summary(&serde_json::json!({})).is_err());
    }
}
