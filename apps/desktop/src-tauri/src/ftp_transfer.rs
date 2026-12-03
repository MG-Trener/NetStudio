//! Streaming transfers for the explicitly connected FTP peer.
use super::{fail, quoted_path, remote_path, safe, Control, Reply};
use crate::local_files;
use netstudio_core::ErrorDto;
use serde::Serialize;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::Mutex,
    time::Instant,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

pub(super) const LIMIT: u64 = 1024 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    id: String,
    state: &'static str,
    bytes: u64,
    total: Option<u64>,
    elapsed_ms: u64,
    cleanup_warning: bool,
}
struct Active {
    snapshot: Snapshot,
    start: Instant,
}
#[derive(Default)]
pub(super) struct Progress(Mutex<Option<Active>>);
impl Progress {
    pub(super) fn begin(&self, id: String, total: Option<u64>) -> Result<(), ErrorDto> {
        if uuid::Uuid::parse_str(&id).is_err() {
            return Err(ErrorDto::validation("Invalid FTP transfer ID"));
        }
        let mut value = self
            .0
            .lock()
            .map_err(|_| fail("FTP progress unavailable"))?;
        *value = Some(Active {
            snapshot: Snapshot {
                id,
                state: "running",
                bytes: 0,
                total,
                elapsed_ms: 0,
                cleanup_warning: false,
            },
            start: Instant::now(),
        });
        Ok(())
    }
    pub(super) fn snapshot(&self) -> Result<Option<Snapshot>, ErrorDto> {
        let value = self
            .0
            .lock()
            .map_err(|_| fail("FTP progress unavailable"))?;
        Ok(value.as_ref().map(|v| {
            let mut s = v.snapshot.clone();
            if s.state == "running" {
                s.elapsed_ms = v.start.elapsed().as_millis().min(u64::MAX as u128) as u64;
            }
            s
        }))
    }
    fn update(&self, bytes: u64) {
        if let Ok(mut v) = self.0.lock() {
            if let Some(v) = v.as_mut() {
                v.snapshot.bytes = bytes;
            }
        }
    }
    fn total(&self, total: Option<u64>) {
        if let Ok(mut v) = self.0.lock() {
            if let Some(v) = v.as_mut() {
                v.snapshot.total = total;
            }
        }
    }
    fn warning(&self) {
        if let Ok(mut v) = self.0.lock() {
            if let Some(v) = v.as_mut() {
                v.snapshot.cleanup_warning = true;
            }
        }
    }
    pub(super) fn finish(&self, state: &'static str) {
        if let Ok(mut v) = self.0.lock() {
            if let Some(v) = v.as_mut() {
                if v.snapshot.state == "running" {
                    v.snapshot.state = state;
                    v.snapshot.elapsed_ms =
                        v.start.elapsed().as_millis().min(u64::MAX as u128) as u64;
                }
            }
        }
    }
}
pub(super) struct Finish<'a>(pub &'a Progress);
impl Drop for Finish<'_> {
    fn drop(&mut self) {
        self.0.finish("interrupted");
    }
}

async fn verify_directory(control: &mut Control, expected: &str) -> Result<(), ErrorDto> {
    if !safe(expected, 2048) {
        return Err(ErrorDto::validation("Verified FTP directory required"));
    }
    let pwd = control.require("PWD", None, &[257]).await?;
    if quoted_path(&pwd.text).as_deref() != Some(expected) {
        return Err(fail("FTP directory changed; refresh before transfer"));
    }
    Ok(())
}
fn selected(meta: &fs::Metadata, size: u64, modified: u64) -> bool {
    meta.is_file()
        && !local_files::is_link(meta)
        && meta.len() == size
        && local_files::modified_ms(meta) == Some(modified)
}
fn check_cancel(token: &CancellationToken) -> Result<(), ErrorDto> {
    if token.is_cancelled() {
        Err(ErrorDto {
            code: "cancelled",
            message: "FTP transfer cancelled; remote outcome may be uncertain",
            retryable: true,
        })
    } else {
        Ok(())
    }
}

pub(super) async fn upload(
    control: &mut Control,
    source: &str,
    size: u64,
    modified: u64,
    directory: &str,
    progress: &Progress,
    token: &CancellationToken,
) -> Result<Reply, ErrorDto> {
    if size > LIMIT {
        return Err(ErrorDto::validation("FTP upload exceeds 1 GiB"));
    }
    let path = local_files::checked_path(source)?;
    if !selected(&local_files::existing(&path)?, size, modified) {
        return Err(fail("Local selection changed; refresh directory"));
    }
    let mut file = fs::File::open(&path).map_err(|_| fail("Cannot open selected local file"))?;
    if !selected(
        &file
            .metadata()
            .map_err(|_| fail("Cannot inspect local file"))?,
        size,
        modified,
    ) {
        return Err(fail("Local selection changed"));
    }
    verify_directory(control, directory).await?;
    let socket = control.passive().await?;
    let response = control.require("STOU", None, &[125, 150]).await?;
    let mut socket = control.protect_data(socket).await?;
    let name = response
        .text
        .strip_prefix("FILE: ")
        .filter(|v| safe(v, 2048))
        .map(str::to_owned);
    let mut buffer = vec![0u8; CHUNK];
    let mut bytes = 0;
    while bytes < size {
        check_cancel(token)?;
        let want = ((size - bytes) as usize).min(CHUNK);
        let n = file
            .read(&mut buffer[..want])
            .map_err(|_| fail("Local file read failed; remote file may be partial"))?;
        if n == 0 {
            return Err(fail("Local file shortened during upload"));
        }
        socket
            .write_all(&buffer[..n])
            .await
            .map_err(|_| fail("FTP upload interrupted; remote file may be partial"))?;
        bytes += n as u64;
        progress.update(bytes);
    }
    if file
        .read(&mut buffer[..1])
        .map_err(|_| fail("Cannot verify local EOF"))?
        != 0
        || !selected(
            &file
                .metadata()
                .map_err(|_| fail("Cannot inspect local file"))?,
            size,
            modified,
        )
        || !selected(&local_files::existing(&path)?, size, modified)
    {
        return Err(fail(
            "Local source changed during transfer; remote file may be partial",
        ));
    }
    socket
        .shutdown()
        .await
        .map_err(|_| fail("FTP upload completion uncertain"))?;
    drop(socket);
    if !matches!(control.response().await?.code, 226 | 250) {
        return Err(fail("FTP upload completion uncertain"));
    }
    let mut reply = Reply::new("completed", true);
    reply.transferred = Some(bytes as usize);
    reply.unique_name = name;
    Ok(reply)
}

struct Stage<'a> {
    path: PathBuf,
    file: Option<fs::File>,
    published: bool,
    progress: &'a Progress,
}
impl Drop for Stage<'_> {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.published {
            if self
                .path
                .parent()
                .is_none_or(|p| local_files::existing(p).is_err())
            {
                self.progress.warning();
                return;
            }
            // Only the app-generated regular staging file; never recursively remove.
            match fs::symlink_metadata(&self.path) {
                Ok(m) if m.is_file() && !local_files::is_link(&m) => {
                    if fs::remove_file(&self.path).is_err() {
                        self.progress.warning();
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => self.progress.warning(),
            }
        }
    }
}
fn size_reply(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}
pub(super) async fn download(
    control: &mut Control,
    remote: &str,
    destination: &str,
    directory: &str,
    progress: &Progress,
    token: &CancellationToken,
) -> Result<Reply, ErrorDto> {
    remote_path(remote)?;
    let path = local_files::checked_path(destination)?;
    let parent = path
        .parent()
        .ok_or_else(|| ErrorDto::validation("Local destination required"))?;
    if path.file_name().is_none() || !local_files::existing(parent)?.is_dir() {
        return Err(ErrorDto::validation("Invalid local destination"));
    }
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(fail("Local destination exists or cannot be verified")),
    }
    verify_directory(control, directory).await?;
    let r = control.command("SIZE", Some(remote)).await?;
    let total = match r.code {
        213 => Some(size_reply(&r.text).ok_or_else(|| fail("Invalid FTP SIZE reply"))?),
        500 | 501 | 502 | 504 | 550 => None,
        _ => return Err(fail("FTP SIZE refused")),
    };
    if total.is_some_and(|v| v > LIMIT) {
        return Err(ErrorDto::validation("FTP download exceeds 1 GiB"));
    }
    progress.total(total);
    let stage_path = parent.join(format!(".netstudio-ftp-{}.part", uuid::Uuid::new_v4()));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage_path)
        .map_err(|_| fail("Cannot create download staging file"))?;
    let mut stage = Stage {
        path: stage_path,
        file: Some(file),
        published: false,
        progress,
    };
    let socket = control.passive().await?;
    control.require("RETR", Some(remote), &[125, 150]).await?;
    let mut socket = control.protect_data(socket).await?;
    let mut buffer = vec![0u8; CHUNK];
    let mut bytes = 0u64;
    loop {
        check_cancel(token)?;
        let n = socket
            .read(&mut buffer)
            .await
            .map_err(|_| fail("FTP download interrupted"))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > LIMIT || total.is_some_and(|v| bytes > v) {
            return Err(fail("FTP download exceeded expected size or limit"));
        }
        stage
            .file
            .as_mut()
            .ok_or_else(|| fail("Download staging unavailable"))?
            .write_all(&buffer[..n])
            .map_err(|_| fail("Local download write failed"))?;
        progress.update(bytes);
    }
    drop(socket);
    if !matches!(control.response().await?.code, 226 | 250) {
        return Err(fail("FTP download completion not confirmed"));
    }
    if total.is_some_and(|v| bytes != v) {
        return Err(fail("FTP download size differs from SIZE reply"));
    }
    check_cancel(token)?;
    stage
        .file
        .as_ref()
        .ok_or_else(|| fail("Download staging unavailable"))?
        .sync_all()
        .map_err(|_| fail("Cannot sync download"))?;
    drop(stage.file.take());
    local_files::existing(parent)?;
    if !local_files::existing(&stage.path)?.is_file() {
        return Err(fail("Download staging changed"));
    }
    local_files::move_no_replace(&stage.path, &path)
        .map_err(|_| fail("Cannot publish download without overwrite"))?;
    stage.published = true;
    let mut reply = Reply::new("completed", true);
    reply.transferred = Some(bytes as usize);
    Ok(reply)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn staging_cleanup_and_stale_metadata() {
        let dir =
            std::env::temp_dir().join(format!("netstudio-ftp-stream-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("sample.part");
        fs::write(&path, b"abc").unwrap();
        let meta = fs::metadata(&path).unwrap();
        let modified = local_files::modified_ms(&meta).unwrap();
        assert!(selected(&meta, 3, modified));
        assert!(!selected(&meta, 4, modified));
        assert!(!selected(&meta, 3, modified.wrapping_add(1)));
        let p = Progress::default();
        p.begin(uuid::Uuid::new_v4().to_string(), Some(3)).unwrap();
        {
            let _stage = Stage {
                path: path.clone(),
                file: Some(fs::File::open(&path).unwrap()),
                published: false,
                progress: &p,
            };
        }
        assert!(!path.exists());
        assert!(!p.snapshot().unwrap().unwrap().cleanup_warning);
        fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn progress_is_bounded_and_terminal() {
        let p = Progress::default();
        assert!(p.begin("bad".into(), None).is_err());
        p.begin(uuid::Uuid::new_v4().to_string(), Some(20)).unwrap();
        p.update(10);
        p.finish("completed");
        p.finish("interrupted");
        let s = p.snapshot().unwrap().unwrap();
        assert_eq!(s.bytes, 10);
        assert_eq!(s.state, "completed");
        assert_eq!(size_reply("1234"), Some(1234));
        assert_eq!(size_reply("12 text"), None);
    }
}
