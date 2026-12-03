use super::{error, validate_path, RemoteState};
use crate::local_files;
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ssh2::{ErrorCode, OpenFlags, OpenType, RenameFlags, Sftp};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::State;
use tokio_util::sync::CancellationToken;

const MAX_BYTES: u64 = 1024 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(600);
const MAX_TREE_ENTRIES: usize = 1000;
const MAX_TREE_DEPTH: usize = 16;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Direction {
    Upload,
    Download,
    RemoteCopy,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    connection_id: String,
    direction: Direction,
    local_path: String,
    remote_path: String,
    remote_source: Option<String>,
    #[serde(default)]
    recursive: bool,
    #[serde(default)]
    resumable: bool,
    resume_from: Option<String>,
    confirmed: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    id: String,
    state: &'static str,
    bytes: u64,
    total: Option<u64>,
    elapsed_ms: u64,
    message: Option<&'static str>,
    cleanup_warning: bool,
    files_done: Option<usize>,
    files_total: Option<usize>,
    partial_directory: bool,
    partial_name: Option<String>,
    resumed_bytes: Option<u64>,
    phase: &'static str,
}

struct Job {
    snapshot: Snapshot,
    cancel: CancellationToken,
}

#[derive(Clone, Default)]
pub struct TransferState(Arc<Mutex<Option<Job>>>);

impl TransferState {
    fn update(&self, id: &str, action: impl FnOnce(&mut Snapshot)) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(job) = guard.as_mut().filter(|j| j.snapshot.id == id) {
                action(&mut job.snapshot);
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

struct Control<'a> {
    state: &'a TransferState,
    id: &'a str,
    cancel: &'a CancellationToken,
    start: Instant,
    base_bytes: u64,
    expected_size: Option<u64>,
}
impl Control<'_> {
    fn check(&self) -> Result<(), ErrorDto> {
        if self.cancel.is_cancelled() {
            return Err(error("cancelled", "Transfer cancelled"));
        }
        if self.start.elapsed() >= DEADLINE {
            return Err(error("timeout", "Transfer deadline exceeded"));
        }
        Ok(())
    }
    fn total(&self, total: u64) -> Result<(), ErrorDto> {
        if total > MAX_BYTES {
            return Err(ErrorDto::validation("File exceeds 1 GiB limit"));
        }
        if let Some(expected) = self.expected_size {
            if total != expected {
                return Err(error(
                    "source_changed",
                    "Source size changed after directory scan",
                ));
            }
        } else {
            self.state.update(self.id, |s| s.total = Some(total));
        }
        Ok(())
    }
    fn progress(&self, bytes: u64) {
        self.state.update(self.id, |s| {
            s.bytes = self.base_bytes + bytes;
            s.elapsed_ms = self.start.elapsed().as_millis().min(u64::MAX as u128) as u64;
        });
    }
    fn phase(&self, phase: &'static str) {
        self.state.update(self.id, |s| s.phase = phase);
    }
    fn cleanup_warning(&self) {
        self.state.update(self.id, |s| s.cleanup_warning = true);
    }
    fn has_cleanup_warning(&self) -> bool {
        self.state
            .0
            .lock()
            .map(|guard| {
                guard
                    .as_ref()
                    .is_some_and(|job| job.snapshot.id == self.id && job.snapshot.cleanup_warning)
            })
            .unwrap_or(true)
    }
}

fn copy_exact(
    reader: &mut impl Read,
    writer: &mut impl Write,
    total: u64,
    ctl: &Control<'_>,
) -> Result<[u8; 32], ErrorDto> {
    ctl.total(total)?;
    ctl.phase("transferring");
    let mut bytes = 0u64;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        ctl.check()?;
        let n = reader
            .read(&mut buffer)
            .map_err(|_| error("transfer", "Source read failed"))?;
        if n == 0 {
            break;
        }
        if bytes + n as u64 > total {
            return Err(error(
                "source_changed",
                "Source size changed during transfer",
            ));
        }
        digest.update(&buffer[..n]);
        let mut offset = 0;
        while offset < n {
            ctl.check()?;
            let written = writer
                .write(&buffer[offset..n])
                .map_err(|_| error("transfer", "Destination write failed"))?;
            if written == 0 {
                return Err(error("transfer", "Destination stopped accepting data"));
            }
            offset += written;
            bytes += written as u64;
            ctl.progress(bytes);
        }
    }
    if bytes != total {
        return Err(error(
            "source_changed",
            "Source size changed during transfer",
        ));
    }
    writer
        .flush()
        .map_err(|_| error("transfer", "Destination flush failed"))?;
    ctl.check()?;
    Ok(digest.finalize().into())
}

fn remote_missing(sftp: &Sftp, path: &Path) -> Result<(), ErrorDto> {
    match sftp.lstat(path) {
        Ok(_) => Err(error(
            "exists",
            "Remote destination already exists; overwrite refused",
        )),
        Err(e) if e.code() == ErrorCode::SFTP(2) => Ok(()),
        Err(_) => Err(error("sftp", "Cannot verify remote destination")),
    }
}

fn local_missing(path: &Path) -> Result<(), ErrorDto> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(error(
            "exists",
            "Local destination already exists; overwrite refused",
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(local_files::fail("Cannot verify local destination")),
    }
}

fn remote_file_path(raw: &str) -> Result<(), ErrorDto> {
    validate_path(raw)?;
    if !raw.starts_with('/')
        || raw.ends_with('/')
        || !raw.rsplit('/').next().is_some_and(super::valid_name)
    {
        return Err(ErrorDto::validation("Select an absolute remote file path"));
    }
    Ok(())
}

fn remote_temp(raw: &str, id: &str) -> String {
    let (parent, _) = raw.rsplit_once('/').expect("validated absolute path");
    format!("{parent}/.netstudio-{id}.part")
}

fn upload(sftp: &Sftp, request: &Request, ctl: &Control<'_>) -> Result<(), ErrorDto> {
    let local = local_files::checked_path(&request.local_path)?;
    if !local_files::existing(&local)?.is_file() {
        return Err(local_files::fail("Select a regular local file"));
    }
    let mut source =
        fs::File::open(&local).map_err(|_| local_files::fail("Cannot open local file"))?;
    let meta = source
        .metadata()
        .map_err(|_| local_files::fail("Cannot inspect local source"))?;
    let total = meta.len();
    ctl.total(total)?;
    super::mutations::check_parents(sftp, &request.remote_path)?;
    let target = Path::new(&request.remote_path);
    remote_missing(sftp, target)?;
    let temp_name = remote_temp(&request.remote_path, ctl.id);
    let temp = Path::new(&temp_name);
    ctl.check()?;
    let mut file = sftp
        .open_mode(
            temp,
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUSIVE,
            0o600,
            OpenType::File,
        )
        .map_err(|_| error("sftp", "Cannot create exclusive remote temporary file"))?;
    let result = (|| {
        copy_exact(&mut source, &mut file, total, ctl)?;
        ctl.phase("verifying");
        file.close()
            .map_err(|_| error("sftp", "Remote file close failed"))?;
        let actual = sftp
            .lstat(temp)
            .map_err(|_| error("sftp", "Cannot verify uploaded size"))?;
        if actual.size != Some(total) {
            return Err(error("transfer", "Uploaded size mismatch"));
        }
        let after = source
            .metadata()
            .map_err(|_| local_files::fail("Cannot recheck local source"))?;
        if after.len() != total || after.modified().ok() != meta.modified().ok() {
            return Err(error("source_changed", "Local source changed"));
        }
        remote_missing(sftp, target)?;
        ctl.check()?;
        // SFTP no-overwrite rename; no overwrite flag or fallback to delete.
        sftp.rename(temp, target, Some(RenameFlags::empty()))
            .map_err(|_| {
                error(
                    "publish",
                    "Remote rename not confirmed; inspect destination before retry",
                )
            })
    })();
    drop(file);
    if let Err(ref e) = result {
        // A failed rename response does not prove that publication failed.
        // Preserve the possible staging path for manual inspection, as for
        // remote copy. Do not issue another remote mutation in this case.
        if e.code == "publish" || sftp.unlink(temp).is_err() {
            ctl.cleanup_warning();
        }
    }
    result
}

fn download(sftp: &Sftp, request: &Request, ctl: &Control<'_>) -> Result<(), ErrorDto> {
    let target = local_files::checked_path(&request.local_path)?;
    let parent = target
        .parent()
        .ok_or_else(|| local_files::fail("Select a destination file"))?;
    if !local_files::existing(parent)?.is_dir() {
        return Err(local_files::fail("Destination directory required"));
    }
    local_missing(&target)?;
    super::mutations::check_parents(sftp, &request.remote_path)?;
    let remote = Path::new(&request.remote_path);
    let before = sftp
        .lstat(remote)
        .map_err(|_| error("sftp", "Cannot inspect remote source"))?;
    if !before.is_file() {
        return Err(ErrorDto::validation(
            "Select a regular remote file; links are not followed automatically",
        ));
    }
    let total = before
        .size
        .ok_or_else(|| error("sftp", "Remote file size unavailable"))?;
    ctl.total(total)?;
    let mut source = sftp
        .open(remote)
        .map_err(|_| error("sftp", "Cannot open remote source"))?;
    let temp = parent.join(format!(".netstudio-{}.part", ctl.id));
    ctl.check()?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|_| local_files::fail("Cannot create exclusive local temporary file"))?;
    let result = (|| {
        copy_exact(&mut source, &mut file, total, ctl)?;
        ctl.phase("verifying");
        file.sync_all()
            .map_err(|_| local_files::fail("Local file sync failed"))?;
        let after = sftp
            .lstat(remote)
            .map_err(|_| error("sftp", "Cannot recheck remote source"))?;
        if after.size != Some(total) || after.mtime != before.mtime || !after.is_file() {
            return Err(error("source_changed", "Remote source changed"));
        }
        ctl.check()?;
        Ok(())
    })();
    drop(file);
    let result = result.and_then(|()| {
        local_files::existing(parent)?;
        ctl.check()?;
        // Same-directory hard link publishes without replacing an existing file.
        // Filesystems without hard links fail safely instead of using overwrite.
        fs::hard_link(&temp, &target).map_err(|_| {
            error(
                "publish",
                "Cannot publish without overwrite; NTFS or hard-link support required",
            )
        })
    });
    if fs::remove_file(&temp).is_err() {
        ctl.cleanup_warning();
    }
    result
}

// The name binds the retained local bytes to the pinned endpoint, exact paths
// and original source metadata. No credentials or plaintext path journal.
fn resume_prefix(
    info: &super::ConnectionInfo,
    request: &Request,
    size: u64,
    modified: u64,
) -> String {
    let mut hash = Sha256::new();
    hash.update(b"netstudio-resume-v1");
    for value in [
        &info.host,
        &info.username,
        &info.fingerprint,
        &request.remote_path,
        &request.local_path,
    ] {
        hash.update((value.len() as u64).to_le_bytes());
        hash.update(value.as_bytes());
    }
    hash.update(info.port.to_le_bytes());
    hash.update(size.to_le_bytes());
    hash.update(modified.to_le_bytes());
    format!(".netstudio-resume-{:x}-", hash.finalize())
}

fn valid_partial_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(".part"))
        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok() && id.len() == 36)
        && super::valid_name(name)
}

fn verify_prefix(
    source: &mut impl Read,
    previous: &mut impl Read,
    staging: &mut impl Write,
    length: u64,
    ctl: &Control<'_>,
) -> Result<(), ErrorDto> {
    ctl.phase("verifying_prefix");
    let mut remaining = length;
    let mut remote_bytes = [0u8; 64 * 1024];
    let mut local_bytes = [0u8; 64 * 1024];
    while remaining > 0 {
        ctl.check()?;
        let count = remaining.min(remote_bytes.len() as u64) as usize;
        source
            .read_exact(&mut remote_bytes[..count])
            .map_err(|_| error("transfer", "Cannot verify remote prefix"))?;
        previous
            .read_exact(&mut local_bytes[..count])
            .map_err(|_| error("integrity", "Retained partial file changed"))?;
        if remote_bytes[..count] != local_bytes[..count] {
            return Err(error(
                "integrity",
                "Partial file differs from remote source; resume refused",
            ));
        }
        // Never modify the previous partial, even if it is a hard link.
        staging
            .write_all(&local_bytes[..count])
            .map_err(|_| local_files::fail("Cannot write verified prefix"))?;
        remaining -= count as u64;
        ctl.progress(length - remaining);
    }
    Ok(())
}

fn download_resumable(
    sftp: &Sftp,
    info: &super::ConnectionInfo,
    request: &Request,
    ctl: &Control<'_>,
) -> Result<(), ErrorDto> {
    let target = local_files::checked_path(&request.local_path)?;
    let parent = target
        .parent()
        .ok_or_else(|| local_files::fail("Select a destination file"))?;
    if !local_files::existing(parent)?.is_dir() {
        return Err(local_files::fail("Destination directory required"));
    }
    local_missing(&target)?;
    super::mutations::check_parents(sftp, &request.remote_path)?;
    let remote = Path::new(&request.remote_path);
    let before = sftp
        .lstat(remote)
        .map_err(|_| error("sftp", "Cannot inspect remote source"))?;
    if !before.is_file() {
        return Err(ErrorDto::validation(
            "Resume requires a regular remote file",
        ));
    }
    let total = before
        .size
        .ok_or_else(|| error("sftp", "Remote file size unavailable"))?;
    let modified = before.mtime.ok_or_else(|| {
        error(
            "sftp",
            "Remote modification time unavailable; resume refused",
        )
    })?;
    ctl.total(total)?;
    let prefix = resume_prefix(info, request, total, modified);
    let mut prior = match request.resume_from.as_deref() {
        Some(name) => {
            if !valid_partial_name(name, &prefix) {
                return Err(error(
                    "source_changed",
                    "Partial name does not match current pinned server, paths or source metadata",
                ));
            }
            let path = parent.join(name);
            let meta = local_files::existing(&path)?;
            if !meta.is_file() || meta.len() > total {
                return Err(error(
                    "integrity",
                    "Invalid retained partial file size or type",
                ));
            }
            let file = fs::File::open(&path)
                .map_err(|_| local_files::fail("Cannot open retained partial"))?;
            let opened = file
                .metadata()
                .map_err(|_| local_files::fail("Cannot inspect retained partial"))?;
            if !opened.is_file() || opened.len() != meta.len() {
                return Err(error("integrity", "Retained partial file changed"));
            }
            Some((file, opened.len()))
        }
        None => None,
    };
    let mut source = sftp
        .open(remote)
        .map_err(|_| error("sftp", "Cannot open remote source"))?;
    let opened = source
        .stat()
        .map_err(|_| error("sftp", "Cannot inspect opened source"))?;
    if !opened.is_file() || opened.size != Some(total) || opened.mtime != Some(modified) {
        return Err(error(
            "source_changed",
            "Remote source changed before transfer",
        ));
    }
    let name = format!("{prefix}{}.part", ctl.id);
    let temp = parent.join(&name);
    ctl.check()?;
    let mut staging = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|_| local_files::fail("Cannot create exclusive resumable temporary file"))?;
    ctl.state.update(ctl.id, |s| s.partial_name = Some(name));
    let result = (|| {
        let offset = if let Some((previous, length)) = prior.as_mut() {
            verify_prefix(&mut source, previous, &mut staging, *length, ctl)?;
            *length
        } else {
            0
        };
        ctl.state.update(ctl.id, |s| s.resumed_bytes = Some(offset));
        let rest_ctl = Control {
            state: ctl.state,
            id: ctl.id,
            cancel: ctl.cancel,
            start: ctl.start,
            base_bytes: offset,
            expected_size: Some(total - offset),
        };
        copy_exact(&mut source, &mut staging, total - offset, &rest_ctl)?;
        ctl.phase("verifying");
        staging
            .sync_all()
            .map_err(|_| local_files::fail("Local file sync failed"))?;
        let after = sftp
            .lstat(remote)
            .map_err(|_| error("sftp", "Cannot recheck remote source"))?;
        let opened_after = source
            .stat()
            .map_err(|_| error("sftp", "Cannot recheck open source"))?;
        if !after.is_file()
            || after.size != Some(total)
            || after.mtime != Some(modified)
            || !opened_after.is_file()
            || opened_after.size != Some(total)
            || opened_after.mtime != Some(modified)
        {
            return Err(error(
                "source_changed",
                "Remote source changed during download",
            ));
        }
        ctl.check()?;
        Ok(())
    })();
    if result.is_err() && staging.sync_all().is_err() {
        ctl.cleanup_warning();
    }
    drop(staging);
    drop(prior);
    result?;
    local_files::existing(parent)?;
    let meta = local_files::existing(&temp)?;
    if !meta.is_file() || meta.len() != total {
        return Err(error("integrity", "Temporary file size or type changed"));
    }
    local_missing(&target)?;
    ctl.check()?;
    // Publish exactly once without replacing an existing destination.
    fs::hard_link(&temp, &target).map_err(|_| {
        error(
            "publish",
            "Cannot publish without overwrite; inspect destination",
        )
    })?;
    if fs::remove_file(&temp).is_err() {
        ctl.cleanup_warning();
    } else {
        ctl.state.update(ctl.id, |s| s.partial_name = None);
    }
    Ok(())
}

fn verify_remote(
    sftp: &Sftp,
    path: &Path,
    total: u64,
    expected: [u8; 32],
    ctl: &Control<'_>,
) -> Result<(), ErrorDto> {
    let stat = sftp
        .lstat(path)
        .map_err(|_| error("integrity", "Cannot inspect temporary remote file"))?;
    if !stat.is_file() || stat.size != Some(total) {
        return Err(error("integrity", "Temporary file type or size mismatch"));
    }
    let mut file = sftp
        .open(path)
        .map_err(|_| error("integrity", "Cannot read temporary remote file"))?;
    let mut digest = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        ctl.check()?;
        let n = file
            .read(&mut buffer)
            .map_err(|_| error("integrity", "Remote verification read failed"))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > total {
            return Err(error(
                "integrity",
                "Temporary file grew during verification",
            ));
        }
        digest.update(&buffer[..n]);
    }
    file.close()
        .map_err(|_| error("integrity", "Remote verification close failed"))?;
    let actual: [u8; 32] = digest.finalize().into();
    if bytes != total || actual != expected {
        return Err(error("integrity", "SHA-256 verification failed"));
    }
    Ok(())
}

fn copy_remote(sftp: &Sftp, request: &Request, ctl: &Control<'_>) -> Result<(), ErrorDto> {
    let source_name = request
        .remote_source
        .as_deref()
        .ok_or_else(|| ErrorDto::validation("Remote source required"))?;
    let target_name = &request.remote_path;
    super::mutations::check_parents(sftp, source_name)?;
    super::mutations::check_parents(sftp, target_name)?;
    let source_path = Path::new(source_name);
    let target = Path::new(target_name);
    let before = sftp
        .lstat(source_path)
        .map_err(|_| error("sftp", "Cannot inspect copy source"))?;
    if !before.is_file() {
        return Err(ErrorDto::validation("Copy requires a regular file"));
    }
    let total = before
        .size
        .ok_or_else(|| error("sftp", "Copy source size unavailable"))?;
    ctl.total(total)?;
    remote_missing(sftp, target)?;
    let mut source = sftp
        .open(source_path)
        .map_err(|_| error("sftp", "Cannot open copy source"))?;
    let opened = source
        .stat()
        .map_err(|_| error("sftp", "Cannot inspect open copy source"))?;
    if !opened.is_file() || opened.size != before.size || opened.mtime != before.mtime {
        return Err(error("source_changed", "Copy source changed"));
    }
    let temp_name = remote_temp(target_name, ctl.id);
    let temp = Path::new(&temp_name);
    ctl.check()?;
    let mut file = sftp
        .open_mode(
            temp,
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUSIVE,
            0o600,
            OpenType::File,
        )
        .map_err(|_| error("sftp", "Cannot create exclusive remote copy temporary file"))?;
    let result = (|| {
        let permissions = file
            .stat()
            .map_err(|_| error("sftp", "Cannot inspect temporary permissions"))?;
        if !permissions.is_file() || permissions.perm.is_none_or(|p| p & 0o077 != 0) {
            return Err(error("permissions", "Copy temporary file is not private"));
        }
        let digest = copy_exact(&mut source, &mut file, total, ctl)?;
        file.close()
            .map_err(|_| error("sftp", "Copy temporary file close failed"))?;
        source
            .close()
            .map_err(|_| error("sftp", "Copy source close failed"))?;
        ctl.phase("verifying");
        verify_remote(sftp, temp, total, digest, ctl)?;
        let after = sftp
            .lstat(source_path)
            .map_err(|_| error("sftp", "Cannot recheck copy source"))?;
        if !after.is_file() || after.size != before.size || after.mtime != before.mtime {
            return Err(error(
                "source_changed",
                "Copy source changed during transfer",
            ));
        }
        super::mutations::check_parents(sftp, target_name)?;
        remote_missing(sftp, target)?;
        ctl.check()?;
        sftp.rename(temp, target, Some(RenameFlags::empty()))
            .map_err(|_| {
                error(
                    "publish",
                    "Remote copy rename not confirmed; inspect both paths before retry",
                )
            })
    })();
    drop(file);
    if let Err(ref e) = result {
        // Leave possible temp for inspection if publication was ambiguous.
        if e.code == "publish" || sftp.unlink(temp).is_err() {
            ctl.cleanup_warning();
        }
    }
    result
}

// A bounded manifest is collected before creating any destination objects.
#[derive(Debug)]
struct TreeEntry {
    relative: String,
    directory: bool,
    size: u64,
}

fn tree_child(parent: &str, name: &str) -> Result<String, ErrorDto> {
    if !super::valid_name(name) || name.len() > 255 {
        return Err(ErrorDto::validation("Invalid directory entry name"));
    }
    let relative = if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    };
    if relative.split('/').count() > MAX_TREE_DEPTH || relative.len() > 4096 {
        return Err(ErrorDto::validation(
            "Directory tree depth or path limit exceeded",
        ));
    }
    Ok(relative)
}

fn tree_remote(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        root.to_owned()
    } else {
        format!("{root}/{relative}")
    }
}

fn tree_local(root: &str, relative: &str) -> Result<std::path::PathBuf, ErrorDto> {
    let raw = if relative.is_empty() {
        root.to_owned()
    } else {
        format!(
            "{}\\{}",
            root.trim_end_matches(['\\', '/']),
            relative.replace('/', "\\")
        )
    };
    local_files::checked_path(&raw)
}

fn add_tree_entry(
    entries: &mut Vec<TreeEntry>,
    total: &mut u64,
    entry: TreeEntry,
) -> Result<(), ErrorDto> {
    if entries.len() >= MAX_TREE_ENTRIES {
        return Err(ErrorDto::validation("Directory tree exceeds 1000 entries"));
    }
    *total = total
        .checked_add(entry.size)
        .filter(|value| *value <= MAX_BYTES)
        .ok_or_else(|| ErrorDto::validation("Directory tree exceeds 1 GiB"))?;
    entries.push(entry);
    Ok(())
}

fn scan_local_tree(root: &str, ctl: &Control<'_>) -> Result<(Vec<TreeEntry>, u64), ErrorDto> {
    let mut entries = Vec::new();
    let mut total = 0;
    let mut pending = vec![String::new()];
    while let Some(relative) = pending.pop() {
        ctl.check()?;
        let path = tree_local(root, &relative)?;
        if !local_files::existing(&path)?.is_dir() {
            return Err(ErrorDto::validation("Select a real directory"));
        }
        for child in
            fs::read_dir(&path).map_err(|_| local_files::fail("Cannot list source directory"))?
        {
            ctl.check()?;
            let child =
                child.map_err(|_| local_files::fail("Cannot read source directory entry"))?;
            let name = child.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| ErrorDto::validation("Non-Unicode file name"))?;
            let relative_child = tree_child(&relative, name)?;
            let metadata = local_files::existing(&tree_local(root, &relative_child)?)?;
            let directory = metadata.is_dir();
            if !directory && !metadata.is_file() {
                return Err(ErrorDto::validation(
                    "Directory contains unsupported file type",
                ));
            }
            add_tree_entry(
                &mut entries,
                &mut total,
                TreeEntry {
                    relative: relative_child.clone(),
                    directory,
                    size: if directory { 0 } else { metadata.len() },
                },
            )?;
            if directory {
                pending.push(relative_child);
            }
        }
    }
    Ok((entries, total))
}

fn scan_remote_tree(
    sftp: &Sftp,
    root: &str,
    ctl: &Control<'_>,
) -> Result<(Vec<TreeEntry>, u64), ErrorDto> {
    let mut entries = Vec::new();
    let mut total = 0;
    let mut pending = vec![String::new()];
    while let Some(relative) = pending.pop() {
        ctl.check()?;
        let raw = tree_remote(root, &relative);
        super::mutations::check_parents(sftp, &raw)?;
        if !sftp
            .lstat(Path::new(&raw))
            .map_err(|_| error("sftp", "Cannot inspect source directory"))?
            .is_dir()
        {
            return Err(ErrorDto::validation("Select a real directory"));
        }
        let mut dir = sftp
            .opendir(Path::new(&raw))
            .map_err(|_| error("sftp", "Cannot list source directory"))?;
        loop {
            ctl.check()?;
            let (name, _) = match dir.readdir() {
                Ok(value) => value,
                Err(e) if e.code() == ErrorCode::Session(-16) && e.message() == "no more files" => {
                    break
                }
                Err(_) => return Err(error("sftp", "Source directory read failed")),
            };
            let name = name
                .to_str()
                .ok_or_else(|| ErrorDto::validation("Non-Unicode file name"))?;
            if name == "." || name == ".." {
                continue;
            }
            let relative_child = tree_child(&relative, name)?;
            let child_raw = tree_remote(root, &relative_child);
            super::mutations::components(&child_raw)?;
            let metadata = sftp
                .lstat(Path::new(&child_raw))
                .map_err(|_| error("sftp", "Cannot inspect source entry"))?;
            let directory = metadata.is_dir();
            if !directory && !metadata.is_file() {
                return Err(ErrorDto::validation(
                    "Directory contains a link or unsupported file type",
                ));
            }
            let size = if directory {
                0
            } else {
                metadata
                    .size
                    .ok_or_else(|| error("sftp", "Source file size unavailable"))?
            };
            add_tree_entry(
                &mut entries,
                &mut total,
                TreeEntry {
                    relative: relative_child.clone(),
                    directory,
                    size,
                },
            )?;
            if directory {
                pending.push(relative_child);
            }
        }
    }
    Ok((entries, total))
}

fn create_tree_directory(sftp: &Sftp, request: &Request, relative: &str) -> Result<(), ErrorDto> {
    if request.direction == Direction::Download {
        let path = tree_local(&request.local_path, relative)?;
        let parent = path
            .parent()
            .ok_or_else(|| ErrorDto::validation("Destination root is not allowed"))?;
        if !local_files::existing(parent)?.is_dir() {
            return Err(ErrorDto::validation(
                "Destination parent must be a directory",
            ));
        }
        local_missing(&path)?;
        fs::create_dir(&path).map_err(|_| local_files::fail("Cannot create new local directory"))
    } else {
        let raw = tree_remote(&request.remote_path, relative);
        super::mutations::check_parents(sftp, &raw)?;
        remote_missing(sftp, Path::new(&raw))?;
        sftp.mkdir(Path::new(&raw), 0o700)
            .map_err(|_| error("sftp", "Cannot create new remote directory"))
    }
}

fn transfer_tree(sftp: &Sftp, request: &Request, ctl: &Control<'_>) -> Result<(), ErrorDto> {
    let source = request
        .remote_source
        .as_deref()
        .unwrap_or(&request.remote_path);
    let (entries, total) = if request.direction == Direction::Upload {
        scan_local_tree(&request.local_path, ctl)?
    } else {
        scan_remote_tree(sftp, source, ctl)?
    };
    // Validate every destination component before creating the root. On Windows,
    // refuse case-folded name collisions instead of silently merging directories.
    let mut local_names = std::collections::HashSet::new();
    for entry in &entries {
        ctl.check()?;
        if request.direction == Direction::Download {
            tree_local(&request.local_path, &entry.relative)?;
            if !local_names.insert(entry.relative.to_lowercase()) {
                return Err(ErrorDto::validation(
                    "Directory contains case-conflicting Windows paths",
                ));
            }
        } else {
            super::mutations::components(&tree_remote(&request.remote_path, &entry.relative))?;
        }
    }
    let files_total = entries.iter().filter(|entry| !entry.directory).count();
    ctl.total(total)?;
    ctl.state.update(ctl.id, |s| {
        s.files_total = Some(files_total);
        s.files_done = Some(0);
    });
    ctl.check()?;
    if let Err(e) = create_tree_directory(sftp, request, "") {
        if e.code == "sftp" || e.code == "local_file" {
            ctl.state.update(ctl.id, |s| s.partial_directory = true);
        }
        return Err(e);
    }
    // Never recursively delete on failure: keep already published files, report partial root.
    ctl.state.update(ctl.id, |s| s.partial_directory = true);
    let mut bytes = 0;
    let mut files_done = 0;
    for entry in entries {
        ctl.check()?;
        if entry.directory {
            create_tree_directory(sftp, request, &entry.relative)?;
            continue;
        }
        let child = Request {
            connection_id: request.connection_id.clone(),
            direction: request.direction,
            local_path: if request.direction == Direction::RemoteCopy {
                String::new()
            } else {
                tree_local(&request.local_path, &entry.relative)?
                    .to_str()
                    .ok_or_else(|| ErrorDto::validation("Invalid local path"))?
                    .to_owned()
            },
            remote_path: tree_remote(&request.remote_path, &entry.relative),
            remote_source: request
                .remote_source
                .as_ref()
                .map(|root| tree_remote(root, &entry.relative)),
            recursive: false,
            resumable: false,
            resume_from: None,
            confirmed: true,
        };
        // Recheck size against the bounded manifest before each transfer.
        let actual = if child.direction == Direction::Upload {
            let meta = local_files::existing(&local_files::checked_path(&child.local_path)?)?;
            if !meta.is_file() {
                return Err(error("source_changed", "Source file type changed"));
            }
            meta.len()
        } else {
            let raw = child.remote_source.as_deref().unwrap_or(&child.remote_path);
            super::mutations::check_parents(sftp, raw)?;
            let meta = sftp
                .lstat(Path::new(raw))
                .map_err(|_| error("sftp", "Cannot recheck source"))?;
            if !meta.is_file() {
                return Err(error("source_changed", "Source file type changed"));
            }
            meta.size
                .ok_or_else(|| error("sftp", "Source file size unavailable"))?
        };
        if actual != entry.size {
            return Err(error(
                "source_changed",
                "Source size changed after directory scan",
            ));
        }
        let file_ctl = Control {
            state: ctl.state,
            id: ctl.id,
            cancel: ctl.cancel,
            start: ctl.start,
            base_bytes: bytes,
            expected_size: Some(entry.size),
        };
        match child.direction {
            Direction::Upload => upload(sftp, &child, &file_ctl)?,
            Direction::Download => download(sftp, &child, &file_ctl)?,
            Direction::RemoteCopy => copy_remote(sftp, &child, &file_ctl)?,
        }
        bytes += entry.size;
        files_done += 1;
        ctl.progress(bytes);
        ctl.state
            .update(ctl.id, |s| s.files_done = Some(files_done));
        if ctl.has_cleanup_warning() {
            return Err(error(
                "transfer",
                "Temporary file cleanup not confirmed; directory transfer stopped",
            ));
        }
    }
    ctl.state.update(ctl.id, |s| s.partial_directory = false);
    Ok(())
}

#[tauri::command]
pub fn sftp_transfer_get(
    connection_id: String,
    remote: State<'_, RemoteState>,
) -> Result<Option<Snapshot>, ErrorDto> {
    let slot = remote.slot(&connection_id)?;
    let guard = slot
        .transfer
        .0
        .lock()
        .map_err(|_| error("internal", "Transfer state unavailable"))?;
    Ok(guard.as_ref().map(|j| j.snapshot.clone()))
}

#[tauri::command]
pub fn sftp_transfer_cancel(
    connection_id: String,
    id: String,
    remote: State<'_, RemoteState>,
) -> Result<(), ErrorDto> {
    let slot = remote.slot(&connection_id)?;
    let mut guard = slot
        .transfer
        .0
        .lock()
        .map_err(|_| error("internal", "Transfer state unavailable"))?;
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
pub fn sftp_transfer_start(
    request: Request,
    remote: State<'_, RemoteState>,
) -> Result<String, ErrorDto> {
    if !request.confirmed {
        return Err(ErrorDto::validation("Confirm both source and destination"));
    }
    remote_file_path(&request.remote_path)?;
    if request.recursive {
        super::mutations::components(&request.remote_path)?;
    }
    if (request.resumable && (request.recursive || request.direction != Direction::Download))
        || (request.resume_from.is_some() && !request.resumable)
    {
        return Err(ErrorDto::validation(
            "Resume supports explicitly selected single-file downloads only",
        ));
    }
    if request
        .resume_from
        .as_ref()
        .is_some_and(|name| name.len() > 160 || !super::valid_name(name))
    {
        return Err(ErrorDto::validation(
            "Enter only the retained partial file name",
        ));
    }
    match request.direction {
        Direction::RemoteCopy => {
            let source = request
                .remote_source
                .as_deref()
                .ok_or_else(|| ErrorDto::validation("Remote source required"))?;
            super::mutations::components(source)?;
            super::mutations::components(&request.remote_path)?;
            if source == request.remote_path
                || !request.local_path.is_empty()
                || (request.recursive && request.remote_path.starts_with(&format!("{source}/")))
            {
                return Err(ErrorDto::validation(
                    "Copy requires distinct remote paths and no local path",
                ));
            }
        }
        _ => {
            if request.remote_source.is_some() {
                return Err(ErrorDto::validation("Unexpected remote source"));
            }
            local_files::checked_path(&request.local_path)?;
        }
    }
    let slot = remote.slot(&request.connection_id)?;
    let state = slot.transfer.clone();
    // Hold the connection while registering the job, preventing disconnect races.
    let connection_guard = slot
        .connection
        .try_lock()
        .map_err(|_| error("busy", "SSH session busy; retry operation"))?;
    if connection_guard.is_none() {
        return Err(error("disconnected", "SSH connection closed"));
    }
    if slot.search.is_active() {
        return Err(error(
            "busy",
            "Another file operation is active on this connection",
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    {
        let mut guard = state
            .0
            .lock()
            .map_err(|_| error("internal", "Transfer state unavailable"))?;
        if guard
            .as_ref()
            .is_some_and(|j| matches!(j.snapshot.state, "running" | "cancelling"))
        {
            return Err(error("busy", "Another transfer is active"));
        }
        *guard = Some(Job {
            snapshot: Snapshot {
                id: id.clone(),
                state: "running",
                bytes: 0,
                total: None,
                elapsed_ms: 0,
                message: None,
                cleanup_warning: false,
                files_done: None,
                files_total: None,
                partial_directory: false,
                partial_name: None,
                resumed_bytes: None,
                phase: "preparing",
            },
            cancel: cancel.clone(),
        });
    }
    drop(connection_guard);
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let worker_state = state.clone();
        let worker_id = task_id.clone();
        let start = Instant::now();
        let outcome = tokio::task::spawn_blocking(move || {
            let ctl = Control {
                state: &worker_state,
                id: &worker_id,
                cancel: &cancel,
                start,
                base_bytes: 0,
                expected_size: None,
            };
            ctl.check()?;
            let guard = slot
                .connection
                .lock()
                .map_err(|_| error("internal", "SSH connection lock unavailable"))?;
            let connection = guard
                .as_ref()
                .filter(|c| c.info.id == request.connection_id)
                .ok_or_else(|| error("disconnected", "SSH connection changed or disconnected"))?;
            if request.recursive {
                return transfer_tree(&connection.sftp, &request, &ctl);
            }
            if request.resumable {
                return download_resumable(&connection.sftp, &connection.info, &request, &ctl);
            }
            match request.direction {
                Direction::Upload => upload(&connection.sftp, &request, &ctl),
                Direction::Download => download(&connection.sftp, &request, &ctl),
                Direction::RemoteCopy => copy_remote(&connection.sftp, &request, &ctl),
            }
        })
        .await
        .unwrap_or_else(|_| Err(error("internal", "Transfer worker failed")));
        state.update(&task_id, |s| {
            s.elapsed_ms = start.elapsed().as_millis().min(u64::MAX as u128) as u64;
            s.phase = "finished";
            match outcome {
                Ok(()) => s.state = "completed",
                Err(e) => {
                    s.state = if e.code == "cancelled" {
                        "cancelled"
                    } else {
                        "failed"
                    };
                    s.message = Some(e.message);
                }
            }
        });
    });
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_is_bounded_and_detects_source_size_change() {
        let state = TransferState::default();
        let cancel = CancellationToken::new();
        let ctl = Control {
            state: &state,
            id: "fixture",
            cancel: &cancel,
            start: Instant::now(),
            base_bytes: 0,
            expected_size: None,
        };
        let mut destination = Vec::new();
        assert!(copy_exact(&mut &b"abc"[..], &mut destination, 3, &ctl).is_ok());
        assert_eq!(destination, b"abc");
        assert!(copy_exact(&mut &b"abc"[..], &mut Vec::new(), 2, &ctl).is_err());
        assert!(copy_exact(&mut &b"abc"[..], &mut Vec::new(), 4, &ctl).is_err());
        assert!(ctl.total(MAX_BYTES + 1).is_err());
        let scanned = Control {
            expected_size: Some(3),
            ..ctl
        };
        assert!(scanned.total(4).is_err());
        assert!(scanned.total(3).is_ok());
        cancel.cancel();
        assert!(copy_exact(&mut &b"abc"[..], &mut Vec::new(), 3, &scanned).is_err());
    }
    #[test]
    fn directory_manifest_limits_and_names() {
        assert!(tree_child("folder", "файл.txt").is_ok());
        for name in ["..", ".", "a/b", "a\\b", ""] {
            assert!(tree_child("", name).is_err());
        }
        assert!(tree_child(&vec!["a"; MAX_TREE_DEPTH].join("/"), "b").is_err());
        let mut entries = Vec::new();
        let mut total = 0;
        for _ in 0..MAX_TREE_ENTRIES {
            add_tree_entry(
                &mut entries,
                &mut total,
                TreeEntry {
                    relative: "x".into(),
                    directory: false,
                    size: 0,
                },
            )
            .unwrap();
        }
        assert!(add_tree_entry(
            &mut entries,
            &mut total,
            TreeEntry {
                relative: "x".into(),
                directory: false,
                size: 0
            }
        )
        .is_err());
        let mut entries = Vec::new();
        assert!(add_tree_entry(
            &mut entries,
            &mut total,
            TreeEntry {
                relative: "x".into(),
                directory: false,
                size: MAX_BYTES + 1
            }
        )
        .is_err());
    }
    #[test]
    fn retained_partial_is_bound_to_endpoint_paths_and_source_metadata() {
        let mut info = super::super::ConnectionInfo {
            id: "fixture-session".into(),
            host: "192.0.2.1".into(),
            port: 22,
            username: "fixture".into(),
            fingerprint: "SHA256:fixture".into(),
        };
        let mut request = Request {
            connection_id: "fixture-session".into(),
            direction: Direction::Download,
            local_path: "C:\\fixture\\file".into(),
            remote_path: "/tmp/file".into(),
            remote_source: None,
            recursive: false,
            resumable: true,
            resume_from: None,
            confirmed: true,
        };
        let original = resume_prefix(&info, &request, 10, 20);
        info.id = "new-session".into();
        request.connection_id = info.id.clone();
        assert_eq!(resume_prefix(&info, &request, 10, 20), original);
        assert_ne!(resume_prefix(&info, &request, 11, 20), original);
        assert_ne!(resume_prefix(&info, &request, 10, 21), original);
        info.port = 2222;
        assert_ne!(resume_prefix(&info, &request, 10, 20), original);
        info.port = 22;
        info.fingerprint = "SHA256:other".into();
        assert_ne!(resume_prefix(&info, &request, 10, 20), original);
        info.fingerprint = "SHA256:fixture".into();
        request.remote_path = "/tmp/other".into();
        assert_ne!(resume_prefix(&info, &request, 10, 20), original);
    }
    #[test]
    fn resume_prefix_verifies_all_retained_bytes_before_continuing() {
        let state = TransferState::default();
        let cancel = CancellationToken::new();
        let ctl = Control {
            state: &state,
            id: "fixture",
            cancel: &cancel,
            start: Instant::now(),
            base_bytes: 0,
            expected_size: None,
        };
        let mut source = &b"abcdef"[..];
        let mut staged = Vec::new();
        verify_prefix(&mut source, &mut &b"abc"[..], &mut staged, 3, &ctl).unwrap();
        assert_eq!(staged, b"abc");
        assert_eq!(source, b"def");
        assert!(
            verify_prefix(&mut &b"abc"[..], &mut &b"axc"[..], &mut Vec::new(), 3, &ctl).is_err()
        );
        assert!(
            verify_prefix(&mut &b"abc"[..], &mut &b"ab"[..], &mut Vec::new(), 3, &ctl).is_err()
        );
        let prefix = ".netstudio-resume-fixture-";
        assert!(valid_partial_name(
            &format!("{prefix}{}.part", uuid::Uuid::new_v4()),
            prefix
        ));
        assert!(!valid_partial_name("../file.part", prefix));
        assert!(!valid_partial_name(
            &format!("other-{}.part", uuid::Uuid::new_v4()),
            prefix
        ));
    }
    #[test]
    fn temporary_path_is_same_directory() {
        assert_eq!(
            remote_temp("/tmp/test.txt", "fixture"),
            "/tmp/.netstudio-fixture.part"
        );
        assert!(remote_file_path("/tmp/test.txt").is_ok());
        assert!(remote_file_path("/tmp/../test.txt").is_err());
        assert!(remote_file_path("/").is_err());
    }
}
