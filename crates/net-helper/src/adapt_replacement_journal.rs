//! Isolated prototype recovery journal; not a trusted Windows writer.
//! Provision only in a verified protected directory while holding the
//! helper-wide exclusive lock. Reopened journals are inspection-only.
//! SQLite commit durability depends on the OS/filesystem and storage device.
use crate::{
    adapt_replacement::{Refusal, Session, Snapshot},
    Trial,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};
use uuid::Uuid;

const APP: i64 = 0x4e534152;
const VERSION: i64 = 1;
const MAX_BYTES: usize = 16_384;
const SCHEMA: &str = "CREATE TABLE replacement_checkpoint (
    slot INTEGER PRIMARY KEY CHECK(slot=1),
    body BLOB NOT NULL CHECK(length(body) BETWEEN 1 AND 16384)
)";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub id: Uuid,
    pub revision: u64,
    pub session: Session,
}

impl Checkpoint {
    fn valid(&self) -> bool {
        !self.id.is_nil()
            && self.revision <= i64::MAX as u64
            && self.session.checkpoint_valid()
    }
    pub fn recovery_required(&self) -> bool {
        !self.session.is_restored()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    Invalid,
    Conflict,
    InspectionOnly,
    Refused(Refusal),
}

fn unavailable<T>(_: T) -> Error {
    Error::Unavailable
}

fn configure(c: &Connection, writable: bool) -> Result<(), Error> {
    c.busy_timeout(Duration::from_secs(2)).map_err(unavailable)?;
    c.pragma_update(None, "trusted_schema", "OFF").map_err(unavailable)?;
    let mode: String = c.pragma_query_value(None, "journal_mode", |r| r.get(0))
        .map_err(unavailable)?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(Error::Unavailable);
    }
    if writable {
        c.pragma_update(None, "synchronous", "FULL").map_err(unavailable)?;
        let sync: i64 = c.pragma_query_value(None, "synchronous", |r| r.get(0))
            .map_err(unavailable)?;
        if sync != 2 {
            return Err(Error::Unavailable);
        }
    }
    Ok(())
}

fn read(c: &Connection) -> Result<Option<Checkpoint>, Error> {
    let count: i64 = c.query_row("SELECT count(*) FROM replacement_checkpoint", [], |r| r.get(0))
        .map_err(unavailable)?;
    if count > 1 {
        return Err(Error::Invalid);
    }
    let raw: Option<Vec<u8>> = c.query_row(
        "SELECT CASE WHEN length(body) BETWEEN 1 AND 16384 THEN body ELSE NULL END
         FROM replacement_checkpoint WHERE slot=1",
        [],
        |r| r.get(0),
    ).optional().map_err(unavailable)?;
    if count == 1 && raw.is_none() {
        return Err(Error::Invalid);
    }
    raw.map(|body| {
        let row: Checkpoint = serde_json::from_slice(&body).map_err(|_| Error::Invalid)?;
        if !row.valid() {
            return Err(Error::Invalid);
        }
        Ok(row)
    }).transpose()
}

fn encode(row: &Checkpoint) -> Result<Vec<u8>, Error> {
    if !row.valid() {
        return Err(Error::Invalid);
    }
    let body = serde_json::to_vec(row).map_err(unavailable)?;
    if body.len() > MAX_BYTES {
        return Err(Error::Invalid);
    }
    Ok(body)
}

/// Commands are helper-internal, not IPC requests. Fresh native evidence,
/// authorization, ownership and an independent watchdog remain external gates.
pub enum Advance<'a> {
    BeginAttempt { observed: &'a Snapshot, trial: &'a Trial },
    FinishAttempt { observed: Option<&'a Snapshot>, verified: bool },
    BeginRestore { observed: &'a Snapshot },
    FinishRestore { observed: Option<&'a Snapshot> },
    MarkUncertain,
}

pub struct Journal {
    conn: Connection,
    writable: bool,
}

impl Journal {
    /// Explicit provisioning only. Never replace or recreate existing files.
    pub fn provision(path: &Path) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::Invalid);
        }
        std::fs::OpenOptions::new().write(true).create_new(true).open(path)
            .map_err(unavailable)?;
        let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(unavailable)?;
        configure(&conn, true)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        tx.execute_batch(SCHEMA).map_err(unavailable)?;
        tx.pragma_update(None, "application_id", APP).map_err(unavailable)?;
        tx.pragma_update(None, "user_version", VERSION).map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(Self { conn, writable: true })
    }

    /// No automatic replay, cleanup or re-adoption after restart. Even a
    /// stable non-original configuration needs independent verification.
    pub fn open_existing(path: &Path) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::Invalid);
        }
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(unavailable)?;
        configure(&conn, false)?;
        let app: i64 = conn.pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(unavailable)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(unavailable)?;
        if app != APP || version != VERSION {
            return Err(Error::Invalid);
        }
        let schema: String = conn.query_row(
            "SELECT sql FROM sqlite_schema WHERE type='table' AND name='replacement_checkpoint'",
            [], |r| r.get(0),
        ).map_err(unavailable)?;
        let objects: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_schema",
            [], |r| r.get(0),
        ).map_err(unavailable)?;
        if schema != SCHEMA || objects != 1 {
            return Err(Error::Invalid);
        }
        let integrity: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(unavailable)?;
        if integrity != "ok" {
            return Err(Error::Invalid);
        }
        read(&conn)?;
        Ok(Self { conn, writable: false })
    }
    pub fn current(&self) -> Result<Option<Checkpoint>, Error> {
        read(&self.conn)
    }
    pub fn begin(&mut self, id: Uuid, original: Snapshot) -> Result<Checkpoint, Error> {
        if !self.writable {
            return Err(Error::InspectionOnly);
        }
        let row = Checkpoint {
            id,
            revision: 0,
            session: Session::new(original).map_err(Error::Refused)?,
        };
        let body = encode(&row)?;
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        if read(&tx)?.is_some() {
            return Err(Error::Conflict);
        }
        tx.execute("INSERT INTO replacement_checkpoint(slot,body) VALUES(1,?1)", [body])
            .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(row)
    }

    /// Compare the exact previous checkpoint and persist the next intent
    /// before any native operation. RecoveryRequired transitions must be
    /// committed even when the model reports a refusal.
    pub fn advance(
        &mut self,
        expected: &Checkpoint,
        event: Advance<'_>,
    ) -> Result<Checkpoint, Error> {
        if !self.writable {
            return Err(Error::InspectionOnly);
        }
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        let mut row = read(&tx)?.ok_or(Error::Conflict)?;
        if &row != expected {
            return Err(Error::Conflict);
        }
        let outcome = match event {
            Advance::BeginAttempt { observed, trial } => row.session.begin_attempt(observed, trial),
            Advance::FinishAttempt { observed, verified } => row.session.finish_attempt(observed, verified),
            Advance::BeginRestore { observed } => row.session.begin_restore(observed),
            Advance::FinishRestore { observed } => row.session.finish_restore(observed),
            Advance::MarkUncertain => { row.session.mark_uncertain(); Ok(()) }
        };
        if row.session == expected.session {
            return outcome.map(|_| row).map_err(Error::Refused);
        }
        row.revision = row.revision.checked_add(1).ok_or(Error::Invalid)?;
        let body = encode(&row)?;
        if tx.execute("UPDATE replacement_checkpoint SET body=?1 WHERE slot=1", params![body])
            .map_err(unavailable)? != 1 {
            return Err(Error::Conflict);
        }
        // Err may mean commit outcome is unknown. Caller must stop all native
        // writes and inspect; never assume that it is safe to retry.
        tx.commit().map_err(unavailable)?;
        outcome.map(|_| row).map_err(Error::Refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapt_replacement::{ManualAddress, Phase};
    use std::{net::Ipv4Addr, path::PathBuf};

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("netstudio-adapt-{}", Uuid::new_v4()));
            std::fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn db(&self) -> PathBuf {
            self.0.join("replacement.sqlite")
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> (Snapshot, Trial) {
        let guid = Uuid::from_u128(1);
        (
            Snapshot {
                guid, index: 7, physical: true, link_up: true, complete: true,
                dhcp_enabled: false, has_default_route: false, manual_route_count: 0,
                addresses: vec![ManualAddress {
                    ip: Ipv4Addr::new(192, 168, 1, 100), prefix: 24, skip_as_source: true,
                }],
                dns: vec![], interface_metric: 25,
            },
            Trial {
                adapter_guid: guid, address: Ipv4Addr::new(192, 168, 50, 10),
                target: Ipv4Addr::new(192, 168, 50, 3), prefix: 24,
            },
        )
    }
    #[test]
    fn pending_intent_survives_restart_without_replay() {
        let temp = Temp::new();
        let (original, trial) = fixture();
        let pending = {
            let mut j = Journal::provision(&temp.db()).unwrap();
            let row = j.begin(Uuid::new_v4(), original.clone()).unwrap();
            let next = j.advance(&row, Advance::BeginAttempt { observed: &original, trial: &trial }).unwrap();
            assert_eq!(j.advance(&row, Advance::MarkUncertain), Err(Error::Conflict));
            next
        };
        let mut reopened = Journal::open_existing(&temp.db()).unwrap();
        assert_eq!(reopened.current().unwrap(), Some(pending.clone()));
        assert!(pending.recovery_required());
        assert_eq!(reopened.advance(&pending, Advance::MarkUncertain), Err(Error::InspectionOnly));
        assert!(Journal::provision(&temp.db()).is_err());
    }
    #[test]
    fn failed_readback_is_durably_recorded_even_on_refusal() {
        let temp = Temp::new();
        let (original, trial) = fixture();
        let mut j = Journal::provision(&temp.db()).unwrap();
        let row = j.begin(Uuid::new_v4(), original.clone()).unwrap();
        let pending = j.advance(&row, Advance::BeginAttempt { observed: &original, trial: &trial }).unwrap();
        assert_eq!(
            j.advance(&pending, Advance::FinishAttempt { observed: None, verified: false }),
            Err(Error::Refused(Refusal::RecoveryRequired))
        );
        drop(j);
        let row = Journal::open_existing(&temp.db()).unwrap().current().unwrap().unwrap();
        assert_eq!(row.revision, 2);
        assert_eq!(row.session.original(), &original);
        assert!(matches!(row.session.phase(), Phase::RecoveryRequired { .. }));
    }
    #[test]
    fn refuses_missing_and_malformed_store_without_recreating() {
        let temp = Temp::new();
        assert!(Journal::open_existing(&temp.db()).is_err());
        assert!(!temp.db().exists());
        drop(Journal::provision(&temp.db()).unwrap());
        let raw = Connection::open(temp.db()).unwrap();
        raw.execute("INSERT INTO replacement_checkpoint(slot,body) VALUES(1,?1)", [b"invalid".as_slice()]).unwrap();
        drop(raw);
        assert!(Journal::open_existing(&temp.db()).is_err());
    }
}
