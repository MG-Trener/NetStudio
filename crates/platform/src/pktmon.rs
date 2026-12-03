//! Read-only Packet Monitor capability and inventory. No capture ownership or mutation.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Query {
    Help,
    Status,
    Filters,
    Components,
    Counters,
}

impl Query {
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Help => &["help"],
            Self::Status => &["status"],
            Self::Filters => &["filter", "list"],
            Self::Components => &["list", "--json"],
            Self::Counters => &["counters", "--json"],
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    pub state: &'static str,
    pub output: Option<String>,
}

impl QueryResult {
    fn unavailable(state: &'static str) -> Self {
        Self {
            state,
            output: None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityHints {
    pub start_mentioned: bool,
    pub stop_mentioned: bool,
    pub filter_mentioned: bool,
    pub convert_mentioned: bool,
    pub native_verified: bool,
}

// Token presence is only a hint, not a syntax, permission or ownership check.
fn capability_hints(output: Option<&str>) -> CapabilityHints {
    let words = output
        .unwrap_or("")
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    let has = |word: &str| words.iter().any(|w| w == word);
    CapabilityHints {
        start_mentioned: has("start"),
        stop_mentioned: has("stop"),
        filter_mentioned: has("filter"),
        convert_mentioned: has("etl2pcap"),
        native_verified: false,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub availability: &'static str,
    pub capture_mode: &'static str,
    pub help: QueryResult,
    pub capability_hints: CapabilityHints,
    pub status: QueryResult,
    pub filters: QueryResult,
    pub components: QueryResult,
    pub counters: QueryResult,
}

fn unavailable(state: &'static str) -> Inventory {
    Inventory {
        availability: state,
        capture_mode: "unavailable",
        help: QueryResult::unavailable(state),
        capability_hints: capability_hints(None),
        status: QueryResult::unavailable(state),
        filters: QueryResult::unavailable(state),
        components: QueryResult::unavailable(state),
        counters: QueryResult::unavailable(state),
    }
}

#[cfg(target_os = "windows")]
async fn read_query(path: &std::path::Path, query: Query) -> QueryResult {
    // Fixed argv, no shell, no elevation, bounded subprocess output and lifetime.
    // Output may be localized; do not infer global capture state from text.
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(6),
        crate::diagnostics::run_with_env(path.to_path_buf(), query.args(), &[]),
    )
    .await;
    match result {
        Ok(Ok(output)) if output.len() <= 256 * 1024 => QueryResult {
            state: "ok",
            output: Some(output),
        },
        Ok(Ok(_)) => QueryResult::unavailable("output_limit"),
        Ok(Err(error)) => QueryResult::unavailable(error.code()),
        Err(_) => QueryResult::unavailable("timeout"),
    }
}

pub async fn inventory() -> Inventory {
    #[cfg(target_os = "windows")]
    {
        use std::path::PathBuf;
        let Some(root) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
            return unavailable("unknown");
        };
        if !root.is_absolute() {
            return unavailable("unknown");
        }
        let path = root.join("System32").join("pktmon.exe");
        if !path.is_file() {
            return unavailable("not_found");
        }
        // At most five sequential six-second reads. Keep successful partial
        // evidence if a later query fails, including timeout or lack of rights.
        let help = read_query(&path, Query::Help).await;
        let capability_hints = capability_hints(help.output.as_deref());
        Inventory {
            availability: "present",
            capture_mode: "inventory_only",
            help,
            capability_hints,
            status: read_query(&path, Query::Status).await,
            filters: read_query(&path, Query::Filters).await,
            components: read_query(&path, Query::Components).await,
            counters: read_query(&path, Query::Counters).await,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Keep fixed query contract compiled on non-Windows without invoking it.
        let _ = [
            Query::Help,
            Query::Status,
            Query::Filters,
            Query::Components,
            Query::Counters,
        ]
        .map(Query::args);
        unavailable("unsupported")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_queries_never_change_capture_or_filters() {
        assert_eq!(Query::Help.args(), &["help"]);
        assert_eq!(Query::Status.args(), &["status"]);
        assert_eq!(Query::Filters.args(), &["filter", "list"]);
        assert_eq!(Query::Components.args(), &["list", "--json"]);
        assert_eq!(Query::Counters.args(), &["counters", "--json"]);
    }

    #[test]
    fn help_is_only_a_hint_not_authorization() {
        let hints = capability_hints(Some("Start | STOP | filter | etl2pcap"));
        assert!(
            hints.start_mentioned
                && hints.stop_mentioned
                && hints.filter_mentioned
                && hints.convert_mentioned
        );
        assert!(!hints.native_verified);
        let hints = capability_hints(Some("restart nonstop filters etl2pcap-extra"));
        assert!(
            !hints.start_mentioned
                && !hints.stop_mentioned
                && !hints.filter_mentioned
                && !hints.convert_mentioned
        );
    }

    #[test]
    fn unavailable_inventory_is_not_a_stopped_capture() {
        let snapshot = unavailable("unsupported");
        assert_eq!(snapshot.capture_mode, "unavailable");
        assert_eq!(snapshot.status.state, "unsupported");
        assert!(snapshot.status.output.is_none());
    }
}
