use super::{error, valid_name, validate_path, RemoteState};
use netstudio_core::ErrorDto;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use ssh2::{ErrorCode, Sftp};
use std::{
    collections::VecDeque,
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::State;
use tokio_util::sync::CancellationToken;

const MAX_ENTRIES: usize = 5000;
const MAX_FILES: usize = 256;
const MAX_FILE: u64 = 512 * 1024;
const MAX_TOTAL: u64 = 16 * 1024 * 1024;
const MAX_MATCHES: usize = 500;
const BUDGET: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Name,
    Content,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    connection_id: String,
    root: String,
    query: String,
    mode: Mode,
    regex: bool,
    case_sensitive: bool,
    max_depth: u8,
    confirmed: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    path: String,
    line: Option<usize>,
    snippet: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    id: String,
    state: &'static str,
    entries: usize,
    files: usize,
    bytes: u64,
    skipped: usize,
    depth_limited: bool,
    hits: Vec<Hit>,
    message: Option<&'static str>,
}

struct Job {
    snapshot: Snapshot,
    cancel: CancellationToken,
}

#[derive(Clone, Default)]
pub struct SearchState(Arc<Mutex<Option<Job>>>);

impl SearchState {
    fn update(&self, id: &str, f: impl FnOnce(&mut Snapshot)) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(job) = guard.as_mut().filter(|j| j.snapshot.id == id) {
                f(&mut job.snapshot);
            }
        }
    }

    pub(super) fn is_active(&self) -> bool {
        self.0
            .lock()
            .map(|g| {
                g.as_ref()
                    .is_some_and(|j| matches!(j.snapshot.state, "running" | "cancelling"))
            })
            .unwrap_or(true)
    }

    pub fn stop_on_exit(&self) {
        if let Ok(guard) = self.0.lock() {
            if let Some(job) = guard.as_ref() {
                job.cancel.cancel();
            }
        }
    }
}

pub(super) fn pattern(query: &str, regex: bool, case_sensitive: bool) -> Result<Regex, ErrorDto> {
    if query.is_empty() || query.len() > 512 {
        return Err(ErrorDto::validation(
            "Search query must contain 1–512 UTF-8 bytes",
        ));
    }
    let expression = if regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    RegexBuilder::new(&expression)
        .case_insensitive(!case_sensitive)
        .size_limit(512 * 1024)
        .dfa_size_limit(512 * 1024)
        .nest_limit(64)
        .build()
        .map_err(|_| ErrorDto::validation("Invalid or excessively complex regular expression"))
}

pub(super) fn absolute(raw: &str) -> Result<(), ErrorDto> {
    validate_path(raw)?;
    if !raw.starts_with('/') || raw.split('/').any(|part| part == ".") {
        return Err(ErrorDto::validation("Use an absolute POSIX path"));
    }
    Ok(())
}

fn join(parent: &str, name: &str) -> String {
    format!("{}/{name}", parent.trim_end_matches('/'))
}

struct Control<'a> {
    state: &'a SearchState,
    id: &'a str,
    cancel: &'a CancellationToken,
    start: Instant,
}

impl Control<'_> {
    fn stop(&self, result: &Snapshot) -> Option<&'static str> {
        if self.cancel.is_cancelled() {
            Some("cancelled")
        } else if self.start.elapsed() >= BUDGET {
            Some("time_limit")
        } else if result.entries >= MAX_ENTRIES {
            Some("entry_limit")
        } else if result.hits.len() >= MAX_MATCHES {
            Some("result_limit")
        } else {
            None
        }
    }

    fn publish(&self, result: &Snapshot) {
        self.state.update(self.id, |s| {
            let cancelling = s.state == "cancelling";
            *s = result.clone();
            if cancelling && s.state == "running" {
                s.state = "cancelling";
            }
        });
    }
}

fn read_text(
    sftp: &Sftp,
    path: &str,
    size: u64,
    result: &mut Snapshot,
    ctl: &Control<'_>,
) -> Result<Option<String>, &'static str> {
    if size > MAX_FILE {
        result.skipped += 1;
        return Ok(None);
    }
    if result.files >= MAX_FILES || size > MAX_TOTAL.saturating_sub(result.bytes) {
        return Err("content_limit");
    }
    result.files += 1;
    let Ok(mut file) = sftp.open(Path::new(path)) else {
        result.skipped += 1;
        return Ok(None);
    };
    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        if let Some(reason) = ctl.stop(result) {
            return Err(reason);
        }
        let remaining = MAX_TOTAL.saturating_sub(result.bytes);
        if remaining == 0 {
            return Err("content_limit");
        }
        let cap = remaining.min(buffer.len() as u64) as usize;
        let n = match file.read(&mut buffer[..cap]) {
            Ok(n) => n,
            Err(_) => {
                result.skipped += 1;
                return Ok(None);
            }
        };
        if n == 0 {
            break;
        }
        result.bytes += n as u64;
        if raw.len() + n > MAX_FILE as usize {
            result.skipped += 1;
            return Ok(None);
        }
        raw.extend_from_slice(&buffer[..n]);
    }
    if raw.contains(&0) || raw.len() as u64 != size {
        result.skipped += 1;
        return Ok(None);
    }
    match String::from_utf8(raw) {
        Ok(text) => Ok(Some(text)),
        Err(_) => {
            result.skipped += 1;
            Ok(None)
        }
    }
}

fn walk(
    sftp: &Sftp,
    request: &Request,
    matcher: &Regex,
    result: &mut Snapshot,
    ctl: &Control<'_>,
) -> Result<Option<&'static str>, ErrorDto> {
    let root = request.root.trim_end_matches('/');
    let root = if root.is_empty() { "/" } else { root };
    let meta = sftp
        .lstat(Path::new(root))
        .map_err(|_| error("sftp", "Cannot inspect search root"))?;
    if !meta.is_dir() {
        return Err(ErrorDto::validation(
            "Search root must be a directory, not a symlink",
        ));
    }
    let mut queue = VecDeque::from([(root.to_owned(), 0u8)]);
    while let Some((parent, depth)) = queue.pop_front() {
        if let Some(reason) = ctl.stop(result) {
            return Ok(Some(reason));
        }
        // Recheck the queued path; symlink traversal is not intentional.
        let Ok(meta) = sftp.lstat(Path::new(&parent)) else {
            result.skipped += 1;
            continue;
        };
        if !meta.is_dir() {
            result.skipped += 1;
            continue;
        }
        let mut dir = match sftp.opendir(Path::new(&parent)) {
            Ok(dir) => dir,
            Err(_) if depth == 0 => return Err(error("sftp", "Cannot open search root")),
            Err(_) => {
                result.skipped += 1;
                continue;
            }
        };
        loop {
            if let Some(reason) = ctl.stop(result) {
                return Ok(Some(reason));
            }
            let (name, _) = match dir.readdir() {
                Ok(row) => row,
                Err(e) if e.code() == ErrorCode::Session(-16) && e.message() == "no more files" => {
                    break
                }
                Err(_) => {
                    result.skipped += 1;
                    break;
                }
            };
            result.entries += 1;
            let Some(name) = name.to_str() else {
                result.skipped += 1;
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            if !valid_name(name) {
                result.skipped += 1;
                continue;
            }
            let path = join(&parent, name);
            if absolute(&path).is_err() {
                result.skipped += 1;
                continue;
            }
            let Ok(stat) = sftp.lstat(Path::new(&path)) else {
                result.skipped += 1;
                continue;
            };
            if stat.is_dir() {
                if depth < request.max_depth {
                    queue.push_back((path.clone(), depth + 1));
                } else {
                    result.depth_limited = true;
                }
            } else if !stat.is_file() {
                result.skipped += 1;
                continue;
            }
            match request.mode {
                Mode::Name => {
                    if matcher.is_match(name) {
                        result.hits.push(Hit {
                            path,
                            line: None,
                            snippet: None,
                        });
                    }
                }
                Mode::Content if stat.is_file() => {
                    let Some(size) = stat.size else {
                        result.skipped += 1;
                        continue;
                    };
                    match read_text(sftp, &path, size, result, ctl) {
                        Ok(Some(text)) => {
                            for (line, value) in text.lines().enumerate() {
                                if let Some(reason) = ctl.stop(result) {
                                    return Ok(Some(reason));
                                }
                                if matcher.is_match(value) {
                                    result.hits.push(Hit {
                                        path: path.clone(),
                                        line: Some(line + 1),
                                        snippet: Some(
                                            value
                                                .chars()
                                                .filter(|c| !c.is_control() || *c == '\t')
                                                .take(320)
                                                .collect(),
                                        ),
                                    });
                                }
                            }
                        }
                        Ok(None) => {}
                        Err(reason) => return Ok(Some(reason)),
                    }
                }
                Mode::Content => {}
            }
            if result.entries.is_multiple_of(16) {
                ctl.publish(result);
            }
        }
        ctl.publish(result);
    }
    Ok(None)
}

#[tauri::command]
pub fn remote_search_get(
    connection_id: String,
    remote: State<'_, RemoteState>,
) -> Result<Option<Snapshot>, ErrorDto> {
    let slot = remote.slot(&connection_id)?;
    let guard = slot
        .search
        .0
        .lock()
        .map_err(|_| error("internal", "Search state unavailable"))?;
    Ok(guard.as_ref().map(|j| j.snapshot.clone()))
}

#[tauri::command]
pub fn remote_search_cancel(
    connection_id: String,
    id: String,
    remote: State<'_, RemoteState>,
) -> Result<(), ErrorDto> {
    let slot = remote.slot(&connection_id)?;
    let mut guard = slot
        .search
        .0
        .lock()
        .map_err(|_| error("internal", "Search state unavailable"))?;
    if let Some(job) = guard
        .as_mut()
        .filter(|j| j.snapshot.id == id && j.snapshot.state == "running")
    {
        job.snapshot.state = "cancelling";
        job.cancel.cancel();
    }
    Ok(())
}

#[tauri::command]
pub fn remote_search_start(
    request: Request,
    remote: State<'_, RemoteState>,
) -> Result<String, ErrorDto> {
    absolute(&request.root)?;
    if !request.confirmed || request.max_depth > 12 {
        return Err(ErrorDto::validation("Confirm search root and depth 0–12"));
    }
    let matcher = pattern(&request.query, request.regex, request.case_sensitive)?;
    let slot = remote.slot(&request.connection_id)?;
    let state = slot.search.clone();
    // Hold the connection while registering the job, preventing disconnect races.
    let connection_guard = slot
        .connection
        .try_lock()
        .map_err(|_| error("busy", "SSH session busy; retry operation"))?;
    if connection_guard.is_none() {
        return Err(error("disconnected", "SSH connection closed"));
    }
    if slot.transfer.is_active() {
        return Err(error(
            "busy",
            "Another file operation is active on this connection",
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    let mut snapshot = Snapshot {
        id: id.clone(),
        state: "running",
        entries: 0,
        files: 0,
        bytes: 0,
        skipped: 0,
        depth_limited: false,
        hits: Vec::new(),
        message: None,
    };
    {
        let mut guard = state
            .0
            .lock()
            .map_err(|_| error("internal", "Search state unavailable"))?;
        if guard
            .as_ref()
            .is_some_and(|j| matches!(j.snapshot.state, "running" | "cancelling"))
        {
            return Err(error("busy", "Another search is active"));
        }
        *guard = Some(Job {
            snapshot: snapshot.clone(),
            cancel: cancel.clone(),
        });
    }
    drop(connection_guard);
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let worker = state.clone();
        let worker_id = task_id.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            let ctl = Control {
                state: &worker,
                id: &worker_id,
                cancel: &cancel,
                start: Instant::now(),
            };
            let result = (|| {
                let guard = slot
                    .connection
                    .lock()
                    .map_err(|_| error("internal", "SSH connection lock unavailable"))?;
                let connection = guard
                    .as_ref()
                    .filter(|c| c.info.id == request.connection_id)
                    .ok_or_else(|| {
                        error("disconnected", "SSH connection changed or disconnected")
                    })?;
                walk(&connection.sftp, &request, &matcher, &mut snapshot, &ctl)
            })();
            match result {
                Ok(None) => snapshot.state = "completed",
                Ok(Some("cancelled")) => snapshot.state = "cancelled",
                Ok(Some(reason)) => {
                    snapshot.state = "limited";
                    snapshot.message = Some(reason);
                }
                Err(e) => {
                    snapshot.state = "failed";
                    snapshot.message = Some(e.message);
                }
            }
            ctl.publish(&snapshot);
        })
        .await;
        if outcome.is_err() {
            state.update(&task_id, |s| {
                s.state = "failed";
                s.message = Some("Search worker failed");
            });
        }
    });
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_regex_and_case_are_distinct() {
        assert!(pattern("a.b", false, false).unwrap().is_match("A.B"));
        assert!(!pattern("a.b", false, true).unwrap().is_match("axb"));
        assert!(pattern("a.b", true, true).unwrap().is_match("axb"));
        assert!(pattern("(", true, true).is_err());
        assert!(pattern("", false, true).is_err());
    }
    #[test]
    fn root_and_join_are_bounded() {
        assert_eq!(join("/", "file"), "/file");
        assert_eq!(join("/var/log/", "file"), "/var/log/file");
        assert!(absolute("/var/log").is_ok());
        assert!(absolute("/var/../etc").is_err());
        assert!(absolute(".").is_err());
    }
}
