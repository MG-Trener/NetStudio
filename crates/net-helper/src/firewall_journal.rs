//! Experimental SQLite journal for a future trusted firewall helper.
//! No ACL, service installation, UAC, or cross-process transaction lock here.
//! Deliberately not wired to the helper executable or desktop. A protected
//! directory and exclusive helper-wide lock must precede production use.
use crate::firewall_policy::RuleState;
use crate::firewall_transaction::{Failure, Journal, Record};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{path::Path, time::Duration};
use uuid::Uuid;

const APPLICATION_ID: i64 = 0x4e534657; // NSFW, independent of desktop database
const VERSION: i64 = 1;
const MAX_RECORD_BYTES: usize = 4096;
const MAX_RECORDS: i64 = 1024;

pub struct SqliteJournal {
    conn: Connection,
}

fn unavailable<T>(_: T) -> Failure {
    Failure::JournalUnavailable
}
fn check_state(id: Uuid, state: &RuleState) -> bool {
    state.spec.id == id && state.spec.validate()
}
fn valid_record(id: Uuid, record: &Record) -> bool {
    if id.is_nil() {
        return false;
    }
    match record {
        Record::Owned(state) => check_state(id, state),
        Record::Pending { before, after } => {
            if before.as_ref().is_some_and(|s| !check_state(id, s))
                || after.as_ref().is_some_and(|s| !check_state(id, s))
            {
                return false;
            }
            match (before, after) {
                (None, Some(new)) => new.enabled,
                (Some(_), None) => true,
                (Some(old), Some(new)) => old.spec == new.spec && old.enabled != new.enabled,
                (None, None) => false,
            }
        }
    }
}
fn encode(id: Uuid, record: &Record) -> Result<Vec<u8>, Failure> {
    if !valid_record(id, record) {
        return Err(Failure::JournalUnavailable);
    }
    let bytes = serde_json::to_vec(record).map_err(unavailable)?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(Failure::JournalUnavailable);
    }
    Ok(bytes)
}
fn decode(id: Uuid, bytes: &[u8]) -> Result<Record, Failure> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(Failure::JournalUnavailable);
    }
    let record: Record = serde_json::from_slice(bytes).map_err(unavailable)?;
    if !valid_record(id, &record) {
        return Err(Failure::JournalUnavailable);
    }
    Ok(record)
}
fn configure(conn: &Connection) -> Result<(), Failure> {
    conn.busy_timeout(Duration::from_secs(2))
        .map_err(unavailable)?;
    conn.pragma_update(None, "trusted_schema", "OFF")
        .map_err(unavailable)?;
    // Use rollback journal with FULL durability; do not silently accept WAL
    // or an unsafe journal mode on a future privileged installation.
    let mode: String = conn
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .map_err(unavailable)?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(Failure::JournalUnavailable);
    }
    conn.pragma_update(None, "synchronous", "FULL")
        .map_err(unavailable)?;
    let sync: i64 = conn
        .pragma_query_value(None, "synchronous", |r| r.get(0))
        .map_err(unavailable)?;
    if sync != 2 {
        return Err(Failure::JournalUnavailable);
    }
    Ok(())
}

impl SqliteJournal {
    /// Provision exactly once, in a directory already protected by the installer.
    /// create_new refuses an existing path; a failed initialization leaves a
    /// file for investigation, never deletes or replaces it automatically.
    pub fn provision(path: &Path) -> Result<Self, Failure> {
        if !path.is_absolute() {
            return Err(Failure::JournalUnavailable);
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
        tx.execute_batch(
            "CREATE TABLE firewall_record (
                id TEXT PRIMARY KEY NOT NULL,
                body BLOB NOT NULL CHECK(length(body) BETWEEN 1 AND 4096)
            ) WITHOUT ROWID;",
        )
        .map_err(unavailable)?;
        tx.pragma_update(None, "application_id", APPLICATION_ID)
            .map_err(unavailable)?;
        tx.pragma_update(None, "user_version", VERSION)
            .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(Self { conn })
    }

    /// Open only an existing provisioned database. Never recreate a missing,
    /// corrupt or future-version database or silently migrate its schema.
    /// Caller must verify directory ACLs, file identity and absence of
    /// reparse points, and hold a separate process-wide transaction lock.
    pub fn open_existing(path: &Path) -> Result<Self, Failure> {
        if !path.is_absolute() {
            return Err(Failure::JournalUnavailable);
        }
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(unavailable)?;
        let app: i64 = conn
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(unavailable)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(unavailable)?;
        if app != APPLICATION_ID || version != VERSION {
            return Err(Failure::JournalUnavailable);
        }
        configure(&conn)?;
        let integrity: String = conn
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(unavailable)?;
        if integrity != "ok" {
            return Err(Failure::JournalUnavailable);
        }
        let mut journal = Self { conn };
        // Reject malformed records on open, not only when selected for change.
        journal.records()?;
        Ok(journal)
    }

    /// Bounded listing for future manual recovery. No OS mutation or
    /// promotion of a pending entry to ownership.
    pub fn records(&mut self) -> Result<Vec<(Uuid, Record)>, Failure> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, CASE WHEN length(body) BETWEEN 1 AND 4096 THEN body ELSE NULL END
             FROM firewall_record ORDER BY id LIMIT 1025",
            )
            .map_err(unavailable)?;
        let mut rows = stmt.query([]).map_err(unavailable)?;
        let mut result = Vec::new();
        while let Some(row) = rows.next().map_err(unavailable)? {
            if result.len() >= MAX_RECORDS as usize {
                return Err(Failure::JournalUnavailable);
            }
            let key: String = row.get(0).map_err(unavailable)?;
            let id = Uuid::parse_str(&key).map_err(unavailable)?;
            if key != id.to_string() {
                return Err(Failure::JournalUnavailable);
            }
            let body: Vec<u8> = row.get(1).map_err(unavailable)?;
            result.push((id, decode(id, &body)?));
        }
        Ok(result)
    }
}
impl Journal for SqliteJournal {
    fn read(&mut self, id: Uuid) -> Result<Option<Record>, Failure> {
        if id.is_nil() {
            return Err(Failure::JournalUnavailable);
        }
        let body: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT CASE WHEN length(body) BETWEEN 1 AND 4096 THEN body ELSE NULL END
             FROM firewall_record WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(unavailable)?;
        body.map(|b| decode(id, &b)).transpose()
    }
    fn replace(&mut self, id: Uuid, value: Option<Record>) -> Result<(), Failure> {
        if id.is_nil() {
            return Err(Failure::JournalUnavailable);
        }
        let body = value.as_ref().map(|v| encode(id, v)).transpose()?;
        let key = id.to_string();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        if let Some(body) = body {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM firewall_record WHERE id=?1)",
                    [&key],
                    |r| r.get(0),
                )
                .map_err(unavailable)?;
            let count: i64 = tx
                .query_row("SELECT count(*) FROM firewall_record", [], |r| r.get(0))
                .map_err(unavailable)?;
            if count > MAX_RECORDS || (!exists && count >= MAX_RECORDS) {
                return Err(Failure::JournalUnavailable);
            }
            tx.execute(
                "INSERT INTO firewall_record(id,body) VALUES (?1,?2)
                        ON CONFLICT(id) DO UPDATE SET body=excluded.body",
                params![key, body],
            )
            .map_err(unavailable)?;
        } else {
            tx.execute("DELETE FROM firewall_record WHERE id=?1", [&key])
                .map_err(unavailable)?;
        }
        // A commit error is not a guarantee of rollback; caller treats it as
        // uncertain and must not retry the OS mutation automatically.
        tx.commit().map_err(unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firewall_policy::Operation;
    use crate::firewall_policy::{Profile, Protocol, RuleSpec, Source};
    use crate::firewall_transaction::{transact, Backend};

    struct Temp(std::path::PathBuf);
    impl Temp {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("netstudio-firewall-fixture-{}", Uuid::new_v4()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn db(&self) -> std::path::PathBuf {
            self.0.join("firewall.sqlite")
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> RuleState {
        RuleState {
            enabled: true,
            spec: RuleSpec {
                id: Uuid::new_v4(),
                protocol: Protocol::Tcp,
                profile: Profile::Private,
                port: 9507,
                source: Source::PrivateNetwork("192.168.50.3".parse().unwrap(), 32),
                description: "Synthetic rule".into(),
            },
        }
    }

    #[test]
    fn pending_and_owned_survive_reopen() {
        let temp = Temp::new();
        let path = temp.db();
        let rule = fixture();
        let id = rule.spec.id;
        let pending = Record::Pending {
            before: None,
            after: Some(rule.clone()),
        };
        {
            let mut j = SqliteJournal::provision(&path).unwrap();
            j.replace(id, Some(pending.clone())).unwrap();
            assert!(SqliteJournal::provision(&path).is_err());
        }
        {
            let mut j = SqliteJournal::open_existing(&path).unwrap();
            assert_eq!(j.records().unwrap(), vec![(id, pending)]);
            j.replace(id, Some(Record::Owned(rule.clone()))).unwrap();
        }
        let mut j = SqliteJournal::open_existing(&path).unwrap();
        assert_eq!(j.read(id).unwrap(), Some(Record::Owned(rule)));
        j.replace(id, None).unwrap();
        drop(j);
        assert!(SqliteJournal::open_existing(&path)
            .unwrap()
            .records()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn missing_future_or_malformed_database_refused() {
        let temp = Temp::new();
        let path = temp.db();
        assert!(SqliteJournal::open_existing(&path).is_err());
        assert!(!path.exists());
        let j = SqliteJournal::provision(&path).unwrap();
        j.conn.pragma_update(None, "user_version", 2).unwrap();
        drop(j);
        assert!(SqliteJournal::open_existing(&path).is_err());
        let raw = Connection::open(&path).unwrap();
        raw.pragma_update(None, "user_version", VERSION).unwrap();
        raw.execute(
            "INSERT INTO firewall_record(id,body) VALUES(?1,?2)",
            params![Uuid::new_v4().to_string(), b"invalid".as_slice()],
        )
        .unwrap();
        drop(raw);
        assert!(SqliteJournal::open_existing(&path).is_err());
    }

    #[test]
    fn invalid_identity_or_transition_rejected() {
        let temp = Temp::new();
        let mut j = SqliteJournal::provision(&temp.db()).unwrap();
        let rule = fixture();
        assert!(j
            .replace(Uuid::new_v4(), Some(Record::Owned(rule.clone())))
            .is_err());
        assert!(j
            .replace(
                rule.spec.id,
                Some(Record::Pending {
                    before: Some(rule.clone()),
                    after: Some(rule)
                })
            )
            .is_err());
        assert!(j.records().unwrap().is_empty());
    }

    #[test]
    fn restart_never_replays_uncertain_os_write() {
        struct Lost {
            writes: usize,
        }
        impl Backend for Lost {
            fn read_exact(&mut self, _: Uuid) -> Result<Option<RuleState>, Failure> {
                Ok(None)
            }
            fn compare_and_apply(
                &mut self,
                _: Uuid,
                _: Option<&RuleState>,
                _: Option<&RuleState>,
            ) -> Result<(), Failure> {
                self.writes += 1;
                Err(Failure::Uncertain)
            }
        }
        let temp = Temp::new();
        let path = temp.db();
        let rule = fixture();
        let mut b = Lost { writes: 0 };
        let mut j = SqliteJournal::provision(&path).unwrap();
        assert_eq!(
            transact(&mut j, &mut b, &rule.spec, Operation::Create),
            Err(Failure::Uncertain)
        );
        drop(j);
        let mut j = SqliteJournal::open_existing(&path).unwrap();
        assert!(matches!(
            j.read(rule.spec.id).unwrap(),
            Some(Record::Pending { .. })
        ));
        assert_eq!(
            transact(&mut j, &mut b, &rule.spec, Operation::Create),
            Err(Failure::Uncertain)
        );
        assert_eq!(b.writes, 1);
    }
}
