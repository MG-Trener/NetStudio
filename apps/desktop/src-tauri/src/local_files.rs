use netstudio_core::ErrorDto;
use serde::Serialize;
use std::{fs, path::{Path, PathBuf}};
use tauri::AppHandle;
use tauri::Manager;

#[derive(Serialize)]
pub struct LocalEntry {
    pub name: String,
    pub path: String,
    pub kind: &'static str,
    pub size: Option<u64>,
}

#[derive(Serialize)]
pub struct LocalListing {
    pub path: String,
    pub parent: Option<String>,
    pub rows: Vec<LocalEntry>,
    pub truncated: bool,
    pub skipped: usize,
}

pub(crate) fn fail(message: &'static str) -> ErrorDto {
    ErrorDto { code: "local_file", message, retryable: true }
}

fn safe_component(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." || name.ends_with([' ', '.'])
        || name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        && !["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|s| matches!(s, "1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³"))
        })
}

#[cfg(windows)]
pub(crate) fn checked_path(raw: &str) -> Result<PathBuf, ErrorDto> {
    use std::path::{Component, Prefix};
    if raw.len() > 4096 || raw.split(['/', '\\']).any(|part| part == "." || part == "..") {
        return Err(ErrorDto::validation("Invalid Windows path"));
    }
    let path = PathBuf::from(raw);
    let mut parts = path.components();
    if !matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || !matches!(parts.next(), Some(Component::RootDir))
        || !parts.all(|p| matches!(p, Component::Normal(n) if n.to_str().is_some_and(safe_component)))
    {
        return Err(ErrorDto::validation("Use an absolute Windows drive path, not UNC/device/relative paths"));
    }
    Ok(path)
}

#[cfg(not(windows))]
pub(crate) fn checked_path(_raw: &str) -> Result<PathBuf, ErrorDto> {
    Err(ErrorDto::validation("Local file manager requires Windows"))
}

pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    { meta.file_type().is_symlink() }
}

pub(crate) fn existing(path: &Path) -> Result<fs::Metadata, ErrorDto> {
    // Reject symlink/junction/reparse traversal in every existing component.
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() { continue; }
        let meta = fs::symlink_metadata(ancestor).map_err(|_| fail("Cannot inspect local path"))?;
        if is_link(&meta) { return Err(fail("Reparse points and symbolic links are not followed")); }
    }
    fs::symlink_metadata(path).map_err(|_| fail("Cannot inspect local file"))
}

#[tauri::command]
pub fn local_home(app: AppHandle) -> Result<String, ErrorDto> {
    let path = app.path().home_dir().map_err(|_| fail("Cannot locate home directory"))?;
    let raw = path.to_str().ok_or_else(|| fail("Unsupported local path encoding"))?;
    checked_path(raw)?;
    Ok(raw.to_owned())
}

#[tauri::command]
pub async fn local_list(path: String) -> Result<LocalListing, ErrorDto> {
    tokio::task::spawn_blocking(move || {
        let dir = checked_path(&path)?;
        if !existing(&dir)?.is_dir() { return Err(fail("Select a directory")); }
        let mut result = LocalListing {
            path,
            parent: dir.parent().and_then(Path::to_str).filter(|s| !s.is_empty()).map(str::to_owned),
            rows: Vec::new(), truncated: false, skipped: 0,
        };
        let start = std::time::Instant::now();
        let mut iter = fs::read_dir(&dir).map_err(|_| fail("Cannot list local directory"))?;
        for _ in 0..1000 {
            if start.elapsed() >= std::time::Duration::from_secs(10) { result.truncated = true; return Ok(result); }
            let Some(entry) = iter.next() else { return Ok(result) };
            let Ok(entry) = entry else { result.skipped += 1; continue };
            let Ok(name) = entry.file_name().into_string() else { result.skipped += 1; continue };
            let full = entry.path();
            let Some(raw) = full.to_str() else { result.skipped += 1; continue };
            if !safe_component(&name) { result.skipped += 1; continue; }
            let Ok(meta) = fs::symlink_metadata(&full) else { result.skipped += 1; continue };
            let kind = if is_link(&meta) { "symlink" } else if meta.is_dir() { "directory" } else if meta.is_file() { "file" } else { "other" };
            result.rows.push(LocalEntry {name, path:raw.to_owned(), kind, size:meta.is_file().then_some(meta.len())});
        }
        result.truncated = true;
        Ok(result)
    }).await.map_err(|_| fail("Local directory worker failed"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_windows_devices_and_invalid_names() {
        for name in ["CON", "nul.txt", "COM1", "LPT².log", "file:stream", "a/../b", "trailing.", "trailing "] {
            assert!(!safe_component(name), "{name}");
        }
        assert!(safe_component("данные лаборатории.txt"));
    }
    #[cfg(windows)]
    #[test]
    fn only_absolute_drive_paths() {
        for path in [r"C:\temp\file.txt", r"D:\"] { assert!(checked_path(path).is_ok()); }
        for path in [r"C:relative", r"\\server\share", r"\\?\C:\file", r"C:\temp\..\file", r"C:\NUL.txt"] {
            assert!(checked_path(path).is_err(), "{path}");
        }
    }
}
