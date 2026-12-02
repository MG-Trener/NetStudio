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

#[derive(Clone, Copy, Deserialize)]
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
        self.0.lock().map(|g| g.as_ref().is_some_and(|j| matches!(j.snapshot.state, "running" | "cancelling"))).unwrap_or(true)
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
        self.state.update(self.id, |s| s.total = Some(total));
        Ok(())
    }
    fn progress(&self, bytes: u64) {
        self.state.update(self.id, |s| {
            s.bytes = bytes;
            s.elapsed_ms = self.start.elapsed().as_millis().min(u64::MAX as u128) as u64;
        });
    }
    fn cleanup_warning(&self) {
        self.state.update(self.id, |s| s.cleanup_warning = true);
    }
}

fn copy_exact(
    reader: &mut impl Read,
    writer: &mut impl Write,
    total: u64,
    ctl: &Control<'_>,
) -> Result<[u8; 32], ErrorDto> {
    ctl.total(total)?;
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
    if result.is_err() && sftp.unlink(temp).is_err() {
        ctl.cleanup_warning();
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

#[tauri::command]
pub fn sftp_transfer_get(connection_id: String, remote: State<'_, RemoteState>) -> Result<Option<Snapshot>, ErrorDto> {
    let slot = remote.slot(&connection_id)?;
    let guard = slot.transfer
        .0
        .lock()
        .map_err(|_| error("internal", "Transfer state unavailable"))?;
    Ok(guard.as_ref().map(|j| j.snapshot.clone()))
}

#[tauri::command]
pub fn sftp_transfer_cancel(connection_id: String, id: String, remote: State<'_, RemoteState>) -> Result<(), ErrorDto> {
    let slot = remote.slot(&connection_id)?;
    let mut guard = slot.transfer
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
    match request.direction {
        Direction::RemoteCopy => {
            let source = request
                .remote_source
                .as_deref()
                .ok_or_else(|| ErrorDto::validation("Remote source required"))?;
            super::mutations::components(source)?;
            super::mutations::components(&request.remote_path)?;
            if source == request.remote_path || !request.local_path.is_empty() {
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
    let connection_guard = slot.connection.try_lock().map_err(|_| error("busy", "SSH session busy; retry operation"))?;
    if connection_guard.is_none() { return Err(error("disconnected", "SSH connection closed")); }
    if slot.search.is_active() {
        return Err(error("busy", "Another file operation is active on this connection"));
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
            };
            ctl.check()?;
            let guard = slot.connection.lock()
                    .map_err(|_| error("internal", "SSH connection lock unavailable"))?;
            let connection = guard
                .as_ref()
                .filter(|c| c.info.id == request.connection_id)
                .ok_or_else(|| error("disconnected", "SSH connection changed or disconnected"))?;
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
        };
        let mut destination = Vec::new();
        assert!(copy_exact(&mut &b"abc"[..], &mut destination, 3, &ctl).is_ok());
        assert_eq!(destination, b"abc");
        assert!(copy_exact(&mut &b"abc"[..], &mut Vec::new(), 2, &ctl).is_err());
        assert!(copy_exact(&mut &b"abc"[..], &mut Vec::new(), 4, &ctl).is_err());
        assert!(ctl.total(MAX_BYTES + 1).is_err());
        cancel.cancel();
        assert!(copy_exact(&mut &b"abc"[..], &mut Vec::new(), 3, &ctl).is_err());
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
