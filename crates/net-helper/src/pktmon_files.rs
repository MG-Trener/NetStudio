//! Bounded file handoff from a completed capture. No converter or IPC here.
//! Caller must verify protected directory/ACL and native file identity;
//! metadata checks alone do not prevent replacement or hardlink races.
use crate::pktmon_session::{Phase, Session};
use netstudio_core::capture::{parse, Capture, MAX_CAPTURE_BYTES};
use std::{
    fs::{self, File, Metadata},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Phase,
    Path,
    Missing,
    Size,
    InvalidCapture,
    Io,
}
fn reparse(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}
fn directory(session: &Session, dir: &Path) -> Result<(), Error> {
    if !dir.is_absolute() || !dir.ends_with(session.identity().id.simple().to_string()) {
        return Err(Error::Path);
    }
    for ancestor in dir.ancestors() {
        let m = fs::symlink_metadata(ancestor).map_err(|_| Error::Path)?;
        if !m.is_dir() || reparse(&m) {
            return Err(Error::Path);
        }
    }
    Ok(())
}
fn checked_file(path: &Path, limit: u64) -> Result<File, Error> {
    let m = fs::symlink_metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::Missing
        } else {
            Error::Io
        }
    })?;
    if !m.is_file() || reparse(&m) {
        return Err(Error::Path);
    }
    if m.len() == 0 || m.len() > limit {
        return Err(Error::Size);
    }
    let f = File::open(path).map_err(|_| Error::Io)?;
    let actual = f.metadata().map_err(|_| Error::Io)?;
    if !actual.is_file() || reparse(&actual) || actual.len() != m.len() {
        return Err(Error::Path);
    }
    Ok(f)
}
fn completed(s: &Session) -> Result<(), Error> {
    if s.phase() != Phase::Finished || !s.capture_verified() {
        Err(Error::Phase)
    } else {
        Ok(())
    }
}
/// ETL input may be up to the configured recording budget; the PCAPNG
/// analyzer has a separate 8 MiB maximum. No truncation is performed.
pub fn conversion_input(s: &Session, dir: &Path) -> Result<PathBuf, Error> {
    completed(s)?;
    directory(s, dir)?;
    let path = dir.join(&s.identity().etl_basename);
    drop(checked_file(
        &path,
        u64::from(s.plan().file_size_mb) * 1024 * 1024,
    )?);
    let output = dir.join(format!("{}.pcapng", s.identity().id.simple()));
    match fs::symlink_metadata(output) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
        _ => Err(Error::Path),
    }
}
/// Parse only a finished session's fixed PCAPNG file, with bounded read
/// and format validation. The caller must separately confirm converter exit.
pub fn read_converted(s: &Session, dir: &Path) -> Result<Capture, Error> {
    completed(s)?;
    directory(s, dir)?;
    let path = dir.join(format!("{}.pcapng", s.identity().id.simple()));
    let file = checked_file(&path, MAX_CAPTURE_BYTES as u64)?;
    let mut bytes = Vec::new();
    file.take(MAX_CAPTURE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Io)?;
    if bytes.len() > MAX_CAPTURE_BYTES {
        return Err(Error::Size);
    }
    if !bytes.starts_with(&[0x0a, 0x0d, 0x0d, 0x0a]) {
        return Err(Error::InvalidCapture);
    }
    parse(&bytes).map_err(|_| Error::InvalidCapture)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktmon_session::{Baseline, Evidence};
    use netstudio_core::capture_plan::{Protocol, Request};
    use Evidence::Verified as V;
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> (Session, Temp) {
        let s = Session::new(
            Request {
                component_id: 4,
                target: "192.0.2.10".parse().unwrap(),
                protocol: Protocol::Tcp,
                port: Some(9507),
                duration_seconds: 30,
                file_size_mb: 1,
                packet_bytes: 128,
                authorized: true,
            },
            0,
        )
        .unwrap();
        let dir = std::env::temp_dir().join(s.identity().id.simple().to_string());
        fs::create_dir(&dir).unwrap();
        (s, Temp(dir))
    }
    fn finish(s: &mut Session) {
        s.arm(
            0,
            Baseline {
                exclusive_lock: true,
                idle: V,
                empty_filters: V,
                component: V,
                private_output: V,
                watchdog_armed: true,
                durable_intent: true,
            },
        )
        .unwrap();
        s.filter_added(1, V, V).unwrap();
        s.start(2, V, V, V).unwrap();
        s.started(3, V, V).unwrap();
        s.stop_requested(4);
        s.stop(5, V, V).unwrap();
        s.stopped(6, V, V).unwrap();
        s.remove_filter(7, V, V).unwrap();
        s.removed(8, V, V).unwrap();
    }
    #[test]
    fn bounds_and_no_overwrite() {
        let (mut s, d) = fixture();
        assert_eq!(conversion_input(&s, &d.0), Err(Error::Phase));
        finish(&mut s);
        let path = d.0.join(&s.identity().etl_basename);
        fs::write(&path, b"fixture").unwrap();
        assert_eq!(conversion_input(&s, &d.0), Ok(path.clone()));
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(1024 * 1024 + 1)
            .unwrap();
        assert_eq!(conversion_input(&s, &d.0), Err(Error::Size));
        fs::write(&path, b"fixture").unwrap();
        let output = d.0.join(format!("{}.pcapng", s.identity().id.simple()));
        fs::write(&output, b"not a capture").unwrap();
        assert_eq!(conversion_input(&s, &d.0), Err(Error::Path));
        assert!(matches!(
            read_converted(&s, &d.0),
            Err(Error::InvalidCapture)
        ));
        File::options()
            .write(true)
            .open(&output)
            .unwrap()
            .set_len(MAX_CAPTURE_BYTES as u64 + 1)
            .unwrap();
        assert!(matches!(read_converted(&s, &d.0), Err(Error::Size)));
    }
}
