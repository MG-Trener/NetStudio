use netstudio_core::ErrorDto;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::AppHandle;
use tauri::Manager;

#[derive(Serialize)]
pub struct LocalEntry {
    pub name: String,
    pub path: String,
    pub kind: &'static str,
    pub size: Option<u64>,
    pub modified: Option<u64>,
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
    ErrorDto {
        code: "local_file",
        message,
        retryable: true,
    }
}

fn safe_component(name: &str) -> bool {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|s| {
            matches!(
                s,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

#[cfg(windows)]
pub(crate) fn checked_path(raw: &str) -> Result<PathBuf, ErrorDto> {
    use std::path::{Component, Prefix};
    if raw.len() > 4096
        || raw
            .split(['/', '\\'])
            .any(|part| part == "." || part == "..")
    {
        return Err(ErrorDto::validation("Invalid Windows path"));
    }
    let path = PathBuf::from(raw);
    let mut parts = path.components();
    if !matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || !matches!(parts.next(), Some(Component::RootDir))
        || !parts
            .all(|p| matches!(p, Component::Normal(n) if n.to_str().is_some_and(safe_component)))
    {
        return Err(ErrorDto::validation(
            "Use an absolute Windows drive path, not UNC/device/relative paths",
        ));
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
    {
        meta.file_type().is_symlink()
    }
}

pub(crate) fn existing(path: &Path) -> Result<fs::Metadata, ErrorDto> {
    // Reject symlink/junction/reparse traversal in every existing component.
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        let meta = fs::symlink_metadata(ancestor).map_err(|_| fail("Cannot inspect local path"))?;
        if is_link(&meta) {
            return Err(fail("Reparse points and symbolic links are not followed"));
        }
    }
    fs::symlink_metadata(path).map_err(|_| fail("Cannot inspect local file"))
}

#[tauri::command]
pub fn local_home(app: AppHandle) -> Result<String, ErrorDto> {
    let path = app
        .path()
        .home_dir()
        .map_err(|_| fail("Cannot locate home directory"))?;
    let raw = path
        .to_str()
        .ok_or_else(|| fail("Unsupported local path encoding"))?;
    checked_path(raw)?;
    Ok(raw.to_owned())
}

#[tauri::command]
pub async fn local_list(path: String) -> Result<LocalListing, ErrorDto> {
    tokio::task::spawn_blocking(move || {
        let dir = checked_path(&path)?;
        if !existing(&dir)?.is_dir() {
            return Err(fail("Select a directory"));
        }
        let mut result = LocalListing {
            path,
            parent: dir
                .parent()
                .and_then(Path::to_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            rows: Vec::new(),
            truncated: false,
            skipped: 0,
        };
        let start = std::time::Instant::now();
        let mut iter = fs::read_dir(&dir).map_err(|_| fail("Cannot list local directory"))?;
        for _ in 0..1000 {
            if start.elapsed() >= std::time::Duration::from_secs(10) {
                result.truncated = true;
                return Ok(result);
            }
            let Some(entry) = iter.next() else {
                return Ok(result);
            };
            let Ok(entry) = entry else {
                result.skipped += 1;
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                result.skipped += 1;
                continue;
            };
            let full = entry.path();
            let Some(raw) = full.to_str() else {
                result.skipped += 1;
                continue;
            };
            if !safe_component(&name) {
                result.skipped += 1;
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&full) else {
                result.skipped += 1;
                continue;
            };
            let kind = if is_link(&meta) {
                "symlink"
            } else if meta.is_dir() {
                "directory"
            } else if meta.is_file() {
                "file"
            } else {
                "other"
            };
            result.rows.push(LocalEntry {
                name,
                path: raw.to_owned(),
                kind,
                size: meta.is_file().then_some(meta.len()),
                modified: modified_ms(&meta),
            });
        }
        result.truncated = true;
        Ok(result)
    })
    .await
    .map_err(|_| fail("Local directory worker failed"))?
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Mkdir,
    Move,
    Delete,
}

#[derive(Clone, Copy, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    File,
    Directory,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MutationRequest {
    operation: Operation,
    source: Option<String>,
    destination: Option<String>,
    expected_kind: Option<Kind>,
    expected_size: Option<u64>,
    expected_modified: Option<u64>,
    confirmed: bool,
    delete_confirmation: Option<String>,
}

#[derive(Serialize)]
pub struct MutationReply {
    state: &'static str,
    message: &'static str,
}

pub(crate) fn modified_ms(meta: &fs::Metadata) -> Option<u64> {
    let millis = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis();
    // Values also cross a JavaScript number boundary.
    (millis <= 9_007_199_254_740_991).then_some(millis as u64)
}

fn nonroot(raw: &str) -> Result<PathBuf, ErrorDto> {
    let path = checked_path(raw)?;
    if path.file_name().is_none() || path.parent().is_none() {
        return Err(ErrorDto::validation("Root cannot be modified"));
    }
    Ok(path)
}

fn vacant(raw: &str) -> Result<PathBuf, ErrorDto> {
    let path = nonroot(raw)?;
    let parent = path
        .parent()
        .ok_or_else(|| fail("Destination parent missing"))?;
    if !existing(parent)?.is_dir() {
        return Err(fail("Destination parent is not a directory"));
    }
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
        Ok(_) => Err(fail("Destination exists; overwrite refused")),
        Err(_) => Err(fail("Cannot verify destination")),
    }
}

fn selected(raw: &str, request: &MutationRequest) -> Result<PathBuf, ErrorDto> {
    let path = nonroot(raw)?;
    let meta = existing(&path)?;
    let kind = if meta.is_file() {
        Some(Kind::File)
    } else if meta.is_dir() {
        Some(Kind::Directory)
    } else {
        None
    };
    if kind.is_none()
        || kind != request.expected_kind
        || request.expected_modified.is_none()
        || modified_ms(&meta) != request.expected_modified
        || (kind == Some(Kind::File) && request.expected_size != Some(meta.len()))
    {
        return Err(fail("Selected item changed; refresh before retry"));
    }
    Ok(path)
}

// MoveFileW refuses an existing destination. Do not replace this with
// std::fs::rename, which may replace an existing Windows file.
#[cfg(windows)]
pub(crate) fn move_no_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // Both buffers are NUL-terminated and live for this call; zero flags:
    // no replacement, no copy-across-volumes fallback, no delayed operation.
    let ok = unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub(crate) fn move_no_replace(_source: &Path, _destination: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Windows only",
    ))
}

fn perform_mutation(request: MutationRequest) -> Result<MutationReply, ErrorDto> {
    if !request.confirmed {
        return Err(ErrorDto::validation("Confirm local file operation"));
    }
    let result = match request.operation {
        Operation::Mkdir => {
            if request.source.is_some()
                || request.expected_kind.is_some()
                || request.delete_confirmation.is_some()
            {
                return Err(ErrorDto::validation("Unexpected source for mkdir"));
            }
            let destination = vacant(
                request
                    .destination
                    .as_deref()
                    .ok_or_else(|| ErrorDto::validation("Destination required"))?,
            )?;
            fs::create_dir(destination)
        }
        Operation::Move => {
            if request.delete_confirmation.is_some() {
                return Err(ErrorDto::validation("Unexpected delete confirmation"));
            }
            let raw = request
                .source
                .as_deref()
                .ok_or_else(|| ErrorDto::validation("Source required"))?;
            let destination = vacant(
                request
                    .destination
                    .as_deref()
                    .ok_or_else(|| ErrorDto::validation("Destination required"))?,
            )?;
            let source = selected(raw, &request)?;
            // Windows compares paths case-insensitively on common filesystems.
            let from = source.to_string_lossy().replace('/', "\\").to_lowercase();
            let to = destination
                .to_string_lossy()
                .replace('/', "\\")
                .to_lowercase();
            if to == from || to.starts_with(&format!("{from}\\")) {
                return Err(ErrorDto::validation(
                    "Destination cannot be source or its descendant",
                ));
            }
            move_no_replace(&source, &destination)
        }
        Operation::Delete => {
            let raw = request
                .source
                .as_deref()
                .ok_or_else(|| ErrorDto::validation("Source required"))?;
            if request.destination.is_some() || request.delete_confirmation.as_deref() != Some(raw)
            {
                return Err(ErrorDto::validation(
                    "Type the exact source path for permanent deletion",
                ));
            }
            let source = selected(raw, &request)?;
            if request.expected_kind == Some(Kind::Directory) {
                fs::remove_dir(source)
            } else {
                fs::remove_file(source)
            }
        }
    };
    Ok(match result {
        Ok(()) => MutationReply { state: "completed", message: "Local operation completed; refresh directory" },
        Err(_) => MutationReply { state: "uncertain", message: "Local operation not confirmed; inspect paths, permissions and directory contents before retrying" },
    })
}

#[tauri::command]
pub async fn local_mutate(request: MutationRequest) -> Result<MutationReply, ErrorDto> {
    tokio::task::spawn_blocking(move || perform_mutation(request))
        .await
        .map_err(|_| fail("Local operation worker failed"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_windows_devices_and_invalid_names() {
        for name in [
            "CON",
            "nul.txt",
            "COM1",
            "LPT².log",
            "file:stream",
            "a/../b",
            "trailing.",
            "trailing ",
        ] {
            assert!(!safe_component(name), "{name}");
        }
        assert!(safe_component("данные лаборатории.txt"));
    }
    #[cfg(windows)]
    #[test]
    fn move_never_replaces_existing_destination() {
        let dir = std::env::temp_dir().join(format!("netstudio-move-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let a = dir.join("a");
        let b = dir.join("b");
        fs::write(&a, b"source").unwrap();
        fs::write(&b, b"destination").unwrap();
        assert!(move_no_replace(&a, &b).is_err());
        assert_eq!(fs::read(&a).unwrap(), b"source");
        assert_eq!(fs::read(&b).unwrap(), b"destination");
        fs::remove_file(&b).unwrap();
        move_no_replace(&a, &b).unwrap();
        assert!(!a.exists());
        assert_eq!(fs::read(&b).unwrap(), b"source");
        fs::remove_dir_all(dir).unwrap();
    }
    #[cfg(windows)]
    #[test]
    fn only_absolute_drive_paths() {
        for path in [r"C:\temp\file.txt", r"D:\"] {
            assert!(checked_path(path).is_ok());
        }
        for path in [
            r"C:relative",
            r"\\server\share",
            r"\\?\C:\file",
            r"C:\temp\..\file",
            r"C:\NUL.txt",
        ] {
            assert!(checked_path(path).is_err(), "{path}");
        }
    }
}
