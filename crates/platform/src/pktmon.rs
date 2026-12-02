//! Read-only Packet Monitor capability and inventory. No capture ownership or mutation.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Query {
    Help,
    Status,
    Filters,
    Components,
}

impl Query {
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Help => &["help"],
            Self::Status => &["status"],
            Self::Filters => &["filter", "list"],
            Self::Components => &["list", "--json"],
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
        Self { state, output: None }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub availability: &'static str,
    pub capture_mode: &'static str,
    pub help: QueryResult,
    pub status: QueryResult,
    pub filters: QueryResult,
    pub components: QueryResult,
}

fn unavailable(state: &'static str) -> Inventory {
    Inventory {
        availability: state,
        capture_mode: "unavailable",
        help: QueryResult::unavailable(state),
        status: QueryResult::unavailable(state),
        filters: QueryResult::unavailable(state),
        components: QueryResult::unavailable(state),
    }
}

#[cfg(target_os = "windows")]
async fn read_query(path: &std::path::Path, query: Query) -> QueryResult {
    // Fixed argv, no shell, no elevation, bounded subprocess output and lifetime.
    // Output may be localized; do not infer global capture state from text.
    match crate::diagnostics::run_with_env(path.to_path_buf(), query.args(), &[]).await {
        Ok(output) => QueryResult { state: "ok", output: Some(output) },
        Err(error) => QueryResult::unavailable(error.code()),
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
        // Bound the entire snapshot, run one read-only process at a time.
        // Preserve per-query failures rather than treating them as empty output.
        let result = tokio::time::timeout(std::time::Duration::from_secs(30), async {
            let help = read_query(&path, Query::Help).await;
            let status = read_query(&path, Query::Status).await;
            let filters = read_query(&path, Query::Filters).await;
            let components = read_query(&path, Query::Components).await;
            Inventory {
                availability: "present",
                capture_mode: "inventory_only",
                help,
                status,
                filters,
                components,
            }
        }).await;
        result.unwrap_or_else(|_| Inventory {
            availability: "present",
            capture_mode: "inventory_only",
            help: QueryResult::unavailable("timeout"),
            status: QueryResult::unavailable("timeout"),
            filters: QueryResult::unavailable("timeout"),
            components: QueryResult::unavailable("timeout"),
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Keep fixed query contract compiled on non-Windows without invoking it.
        let _ = [Query::Help, Query::Status, Query::Filters, Query::Components].map(Query::args);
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
    }

    #[test]
    fn unavailable_inventory_is_not_a_stopped_capture() {
        let snapshot = unavailable("unsupported");
        assert_eq!(snapshot.capture_mode, "unavailable");
        assert_eq!(snapshot.status.state, "unsupported");
        assert!(snapshot.status.output.is_none());
    }
}
