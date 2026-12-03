//! Isolated, single-slot persistent capture checkpoint. NOT an ownership
//! credential or a native recovery executor. Caller must hold the protected
//! global helper lock across all checkpoints and native actions.
use crate::pktmon_session::{Phase, Session};
use netstudio_core::capture_plan::{prepare, Protocol, Request};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, path::Path, time::Duration};
use uuid::Uuid;

const APP: i64 = 0x4e535043;
const VERSION: i64 = 1;
const MAX_RECORD: usize = 2048;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    Conflict,
    Invalid,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Checkpoint {
    pub id: Uuid,
    pub phase: Phase,
    pub component_id: u32,
    pub target: IpAddr,
    pub protocol: Protocol,
    pub port: Option<u16>,
    pub duration_seconds: u16,
    pub file_size_mb: u16,
    pub packet_bytes: u16,
    pub capture_verified: bool,
}
impl Checkpoint {
    pub fn from_session(s: &Session) -> Result<Self, Error> {
        let p = s.plan();
        Ok(Self {
            id: s.identity().id,
            phase: s.phase(),
            component_id: p.component_id,
            target: p.target.parse().map_err(|_| Error::Invalid)?,
            protocol: p.protocol,
            port: p.port,
            duration_seconds: p.duration_seconds,
            file_size_mb: p.file_size_mb,
            packet_bytes: p.packet_bytes,
            capture_verified: s.capture_verified(),
        })
    }
    fn valid(&self) -> bool {
        !self.id.is_nil()
            && prepare(Request {
                component_id: self.component_id,
                target: self.target,
                protocol: self.protocol,
                port: self.port,
                duration_seconds: self.duration_seconds,
                file_size_mb: self.file_size_mb,
                packet_bytes: self.packet_bytes,
                authorized: true,
            })
            .is_ok()
            && (!matches!(
                self.phase,
                Phase::Capturing | Phase::StopRequired | Phase::Stopping
            ) || self.capture_verified)
            && (!matches!(
                self.phase,
                Phase::Prepared | Phase::AddingFilter | Phase::FilterReady | Phase::Starting
            ) || !self.capture_verified)
    }
    fn same_config(&self, other: &Self) -> bool {
        let mut comparable = self.clone();
        comparable.phase = other.phase;
        comparable.capture_verified = other.capture_verified;
        &comparable == other
    }
    /// Only evidence for manual investigation after restart. No automatic
    /// reconstruction of Session or reuse of the old monotonic deadline.
    pub fn recovery_required(&self) -> bool {
        !matches!(self.phase, Phase::Prepared | Phase::Finished)
    }
}
fn unavailable<T>(_: T) -> Error {
    Error::Unavailable
}
fn configure(c: &Connection) -> Result<(), Error> {
    c.busy_timeout(Duration::from_secs(2))
        .map_err(unavailable)?;
    c.pragma_update(None, "trusted_schema", "OFF")
        .map_err(unavailable)?;
    let mode: String = c
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .map_err(unavailable)?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(Error::Unavailable);
    }
    c.pragma_update(None, "synchronous", "FULL")
        .map_err(unavailable)?;
    let sync: i64 = c
        .pragma_query_value(None, "synchronous", |r| r.get(0))
        .map_err(unavailable)?;
    if sync != 2 {
        return Err(Error::Unavailable);
    }
    Ok(())
}
fn read(c: &Connection) -> Result<Option<Checkpoint>, Error> {
    let raw:Option<Vec<u8>>=c.query_row("SELECT CASE WHEN length(body) BETWEEN 1 AND 2048 THEN body ELSE NULL END FROM capture_checkpoint WHERE slot=1",[],|r|r.get(0)).optional().map_err(unavailable)?;
    raw.map(|b| {
        if b.len() > MAX_RECORD {
            return Err(Error::Invalid);
        }
        let v: Checkpoint = serde_json::from_slice(&b).map_err(unavailable)?;
        if !v.valid() {
            return Err(Error::Invalid);
        }
        Ok(v)
    })
    .transpose()
}
fn allowed(old: &Checkpoint, new: &Checkpoint) -> bool {
    use Phase::*;
    if !old.same_config(new) || (old.capture_verified && !new.capture_verified) {
        return false;
    }
    if !old.capture_verified
        && new.capture_verified
        && !(old.phase == Starting && new.phase == Capturing)
    {
        return false;
    }
    matches!(
        (old.phase, new.phase),
        (Prepared, AddingFilter | Finished | RecoveryRequired)
            | (AddingFilter, FilterReady | RecoveryRequired)
            | (
                FilterReady,
                Starting | FilterCleanupRequired | RecoveryRequired
            )
            | (Starting, Capturing | RecoveryRequired)
            | (Capturing, StopRequired | RecoveryRequired)
            | (StopRequired, Stopping | RecoveryRequired)
            | (Stopping, FilterCleanupRequired | RecoveryRequired)
            | (FilterCleanupRequired, RemovingFilter | RecoveryRequired)
            | (RemovingFilter, Finished | RecoveryRequired)
    )
}
pub struct Journal {
    conn: Connection,
}
impl Journal {
    /// Installer-only provisioning in a protected directory; never recreate.
    pub fn provision(path: &Path) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::Invalid);
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(unavailable)?;
        let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(unavailable)?;
        configure(&conn)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        tx.execute_batch("CREATE TABLE capture_checkpoint(slot INTEGER PRIMARY KEY CHECK(slot=1),body BLOB NOT NULL CHECK(length(body) BETWEEN 1 AND 2048));").map_err(unavailable)?;
        tx.pragma_update(None, "application_id", APP)
            .map_err(unavailable)?;
        tx.pragma_update(None, "user_version", VERSION)
            .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(Self { conn })
    }
    pub fn open_existing(path: &Path) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::Invalid);
        }
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(unavailable)?;
        let app: i64 = conn
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(unavailable)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(unavailable)?;
        if app != APP || version != VERSION {
            return Err(Error::Unavailable);
        }
        configure(&conn)?;
        let integrity: String = conn
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(unavailable)?;
        if integrity != "ok" {
            return Err(Error::Unavailable);
        }
        read(&conn)?;
        Ok(Self { conn })
    }
    pub fn current(&self) -> Result<Option<Checkpoint>, Error> {
        read(&self.conn)
    }
    /// Compare exact previous checkpoint; write next state before invoking
    /// corresponding native action. A failed commit is uncertain. Never retry
    /// native action on this basis. No automatic clearing of recovery records.
    pub fn save(&mut self, expected: Option<&Checkpoint>, next: &Checkpoint) -> Result<(), Error> {
        if !next.valid() {
            return Err(Error::Invalid);
        }
        let body = serde_json::to_vec(next).map_err(unavailable)?;
        if body.len() > MAX_RECORD {
            return Err(Error::Invalid);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        let old = read(&tx)?;
        if old.as_ref() != expected {
            return Err(Error::Conflict);
        }
        if !match &old {
            None => next.phase == Phase::Prepared,
            Some(old) => allowed(old, next),
        } {
            return Err(Error::Conflict);
        }
        tx.execute("INSERT INTO capture_checkpoint(slot,body) VALUES(1,?1) ON CONFLICT(slot) DO UPDATE SET body=excluded.body",params![body]).map_err(unavailable)?;
        tx.commit().map_err(unavailable)
    }
    /// Explicit retirement of a completed or never-armed record only.
    /// No automatic removal of recovery-required state or packet files.
    pub fn retire(&mut self, expected: &Checkpoint) -> Result<(), Error> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        if read(&tx)?.as_ref() != Some(expected) || expected.recovery_required() {
            return Err(Error::Conflict);
        }
        tx.execute("DELETE FROM capture_checkpoint WHERE slot=1", [])
            .map_err(unavailable)?;
        tx.commit().map_err(unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> (Temp, Checkpoint) {
        let dir = std::env::temp_dir().join(format!("ns-pktmon-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        (
            Temp(dir),
            Checkpoint {
                id: Uuid::new_v4(),
                phase: Phase::Prepared,
                component_id: 4,
                target: "192.0.2.10".parse().unwrap(),
                protocol: Protocol::Tcp,
                port: Some(9507),
                duration_seconds: 30,
                file_size_mb: 16,
                packet_bytes: 128,
                capture_verified: false,
            },
        )
    }
    #[test]
    fn pending_survives_restart_and_blocks_replacement() {
        let (dir, prepared) = fixture();
        let path = dir.0.join("capture.sqlite");
        let mut j = Journal::provision(&path).unwrap();
        j.save(None, &prepared).unwrap();
        let mut pending = prepared.clone();
        pending.phase = Phase::AddingFilter;
        j.save(Some(&prepared), &pending).unwrap();
        drop(j);
        let mut j = Journal::open_existing(&path).unwrap();
        assert_eq!(j.current().unwrap(), Some(pending.clone()));
        assert!(pending.recovery_required());
        assert_eq!(j.retire(&pending), Err(Error::Conflict));
        assert_eq!(j.save(None, &prepared), Err(Error::Conflict));
    }
    #[test]
    fn rejects_skips_changed_config_and_false_capture() {
        let (dir, p) = fixture();
        let mut j = Journal::provision(&dir.0.join("capture.sqlite")).unwrap();
        j.save(None, &p).unwrap();
        let mut n = p.clone();
        n.phase = Phase::Starting;
        assert_eq!(j.save(Some(&p), &n), Err(Error::Conflict));
        n.phase = Phase::AddingFilter;
        n.port = Some(22);
        assert_eq!(j.save(Some(&p), &n), Err(Error::Conflict));
        n = p.clone();
        n.phase = Phase::Finished;
        n.capture_verified = true;
        assert_eq!(j.save(Some(&p), &n), Err(Error::Conflict));
        j.retire(&p).unwrap();
        assert!(j.current().unwrap().is_none());
    }
}
