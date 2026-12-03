//! Nonblocking OS-level exclusive file lock for a future trusted helper.
//! Rust 1.89+ (File::try_lock). This is not an ACL or identity check.
//! The installer must provision firewall.lock and firewall.sqlite in a
//! verified protected local directory, with no untrusted writable ancestors,
//! links or alternate paths. No lock file is created/deleted on normal use.
use crate::firewall_journal::SqliteJournal;
use crate::firewall_policy::{Operation, RuleSpec, RuleState};
use crate::firewall_transaction::{self, Backend, Failure, Record, RecoveryEvidence};
use std::{
    fs::{File, OpenOptions},
    path::Path,
};
use uuid::Uuid;

/// Keeps the lock for the complete intent/read/apply/readback/commit
/// sequence. The journal is closed before the lock handle is dropped.
pub struct LockedJournal {
    journal: SqliteJournal,
    _lock: File,
}

impl LockedJournal {
    /// Caller must first verify trusted installation and directory/file
    /// identity/ACL. This library deliberately cannot establish that trust.
    pub fn open_in_verified_directory(directory: &Path) -> Result<Self, Failure> {
        if !directory.is_absolute() {
            return Err(Failure::JournalUnavailable);
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .open(directory.join("firewall.lock"))
            .map_err(|_| Failure::JournalUnavailable)?;
        if !lock
            .metadata()
            .map_err(|_| Failure::JournalUnavailable)?
            .is_file()
        {
            return Err(Failure::JournalUnavailable);
        }
        // Never wait indefinitely; never unlink a lock file on contention.
        lock.try_lock().map_err(|_| Failure::JournalUnavailable)?;
        let journal = SqliteJournal::open_existing(&directory.join("firewall.sqlite"))?;
        Ok(Self {
            journal,
            _lock: lock,
        })
    }

    pub fn transact(
        &mut self,
        backend: &mut impl Backend,
        spec: &RuleSpec,
        operation: Operation,
    ) -> Result<Option<RuleState>, Failure> {
        firewall_transaction::transact(&mut self.journal, backend, spec, operation)
    }

    pub fn inspect_pending(
        &mut self,
        backend: &mut impl Backend,
        id: Uuid,
    ) -> Result<Option<RecoveryEvidence>, Failure> {
        firewall_transaction::inspect_pending(&mut self.journal, backend, id)
    }

    pub fn records(&mut self) -> Result<Vec<(Uuid, Record)>, Failure> {
        self.journal.records()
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
    fn directory() -> Temp {
        let path = std::env::temp_dir().join(format!("netstudio-firewall-lock-{}", Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        Temp(path)
    }
    #[test]
    fn refuses_missing_lock_and_serializes_independent_handles() {
        let dir = directory();
        drop(SqliteJournal::provision(&dir.0.join("firewall.sqlite")).unwrap());
        assert!(LockedJournal::open_in_verified_directory(&dir.0).is_err());
        let lock = dir.0.join("firewall.lock");
        drop(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)
                .unwrap(),
        );
        let first = LockedJournal::open_in_verified_directory(&dir.0).unwrap();
        assert!(LockedJournal::open_in_verified_directory(&dir.0).is_err());
        drop(first);
        assert!(LockedJournal::open_in_verified_directory(&dir.0).is_ok());
        assert!(lock.exists());
    }
    #[test]
    fn missing_database_does_not_leave_lock_held() {
        let dir = directory();
        drop(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.0.join("firewall.lock"))
                .unwrap(),
        );
        assert!(LockedJournal::open_in_verified_directory(&dir.0).is_err());
        drop(SqliteJournal::provision(&dir.0.join("firewall.sqlite")).unwrap());
        assert!(LockedJournal::open_in_verified_directory(&dir.0).is_ok());
    }
}
