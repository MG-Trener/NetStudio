//! Transaction protocol for a future privileged firewall helper.
//! No live OS adapter is provided. Journal implementations must be trusted,
//! serialized across processes, and crash-durable before any real mutation.
use crate::firewall_policy::{desired_state, Operation, Refusal, RuleSpec, RuleState};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Record {
    Owned(RuleState),
    Pending {
        before: Option<RuleState>,
        after: Option<RuleState>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Policy(Refusal),
    JournalUnavailable,
    ReadUnavailable,
    Uncertain,
}

/// Implementations must make replacement atomic/durable, including deletion.
/// Err does not prove that a write did not commit. The store is helper-owned
/// and inaccessible to unprivileged callers. Never synthesize receipts from
/// an OS rule or an untrusted request.
pub trait Journal {
    fn read(&mut self, id: Uuid) -> Result<Option<Record>, Failure>;
    fn replace(&mut self, id: Uuid, value: Option<Record>) -> Result<(), Failure>;
}

/// Readback must cover every enforced condition and prove absence or exact
/// identity. Unknown fields, ambiguous names, provider errors and partial
/// inventory must fail, not be treated as None. Apply must use a fixed narrow
/// operation and compare expected state; never accept arbitrary commands.
pub trait Backend {
    fn read_exact(&mut self, id: Uuid) -> Result<Option<RuleState>, Failure>;
    fn compare_and_apply(
        &mut self,
        id: Uuid,
        before: Option<&RuleState>,
        after: Option<&RuleState>,
    ) -> Result<(), Failure>;
}

/// Caller must hold an exclusive trusted helper transaction lock for the
/// entire call. No automatic retry/rollback after an uncertain write.
pub fn transact(
    journal: &mut impl Journal,
    backend: &mut impl Backend,
    spec: &RuleSpec,
    operation: Operation,
) -> Result<Option<RuleState>, Failure> {
    if !spec.validate() {
        return Err(Failure::Policy(Refusal::InvalidSpec));
    }
    let owned = match journal
        .read(spec.id)
        .map_err(|_| Failure::JournalUnavailable)?
    {
        None => None,
        Some(Record::Owned(state)) => Some(state),
        Some(Record::Pending { .. }) => return Err(Failure::Uncertain),
    };
    let observed = backend
        .read_exact(spec.id)
        .map_err(|_| Failure::ReadUnavailable)?;
    let after = desired_state(spec, operation, owned.as_ref(), observed.as_ref(), false)
        .map_err(Failure::Policy)?;
    // No-op enable/disable still requires confirmed ownership and readback.
    if observed == after {
        return Ok(after);
    }
    let pending = Record::Pending {
        before: observed.clone(),
        after: after.clone(),
    };
    journal
        .replace(spec.id, Some(pending))
        .map_err(|_| Failure::JournalUnavailable)?;
    // Any error here leaves the pending record intact; mutation may have occurred.
    backend
        .compare_and_apply(spec.id, observed.as_ref(), after.as_ref())
        .map_err(|_| Failure::Uncertain)?;
    let actual = backend
        .read_exact(spec.id)
        .map_err(|_| Failure::Uncertain)?;
    if actual != after {
        return Err(Failure::Uncertain);
    }
    journal
        .replace(spec.id, after.clone().map(Record::Owned))
        .map_err(|_| Failure::Uncertain)?;
    Ok(after)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryEvidence {
    BeforeObserved,
    AfterObserved,
    DifferentOrUnknown,
}

/// Read-only evidence for manual investigation. Even exact matching content
/// cannot prove which process created/replaced the rule after a crash.
/// Never promotes ownership, clears a pending record or mutates the OS.
pub fn inspect_pending(
    journal: &mut impl Journal,
    backend: &mut impl Backend,
    id: Uuid,
) -> Result<Option<RecoveryEvidence>, Failure> {
    let Some(Record::Pending { before, after }) =
        journal.read(id).map_err(|_| Failure::JournalUnavailable)?
    else {
        return Ok(None);
    };
    let result = match backend.read_exact(id) {
        Ok(actual) if actual == before => RecoveryEvidence::BeforeObserved,
        Ok(actual) if actual == after => RecoveryEvidence::AfterObserved,
        _ => RecoveryEvidence::DifferentOrUnknown,
    };
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firewall_policy::{Profile, Protocol, Source};
    #[derive(Default)]
    struct Memory {
        value: Option<Record>,
        writes: usize,
        fail_at: Option<usize>,
    }
    impl Journal for Memory {
        fn read(&mut self, _: Uuid) -> Result<Option<Record>, Failure> {
            Ok(self.value.clone())
        }
        fn replace(&mut self, _: Uuid, value: Option<Record>) -> Result<(), Failure> {
            self.writes += 1;
            if self.fail_at == Some(self.writes) {
                return Err(Failure::JournalUnavailable);
            }
            self.value = value;
            Ok(())
        }
    }
    #[derive(Default)]
    struct Mock {
        value: Option<RuleState>,
        writes: usize,
        lose_reply: bool,
        wrong_readback: bool,
        read_failure: bool,
    }
    impl Backend for Mock {
        fn read_exact(&mut self, _: Uuid) -> Result<Option<RuleState>, Failure> {
            if self.read_failure {
                return Err(Failure::ReadUnavailable);
            }
            Ok(self.value.clone())
        }
        fn compare_and_apply(
            &mut self,
            _: Uuid,
            before: Option<&RuleState>,
            after: Option<&RuleState>,
        ) -> Result<(), Failure> {
            self.writes += 1;
            if self.value.as_ref() != before {
                return Err(Failure::Uncertain);
            }
            if !self.wrong_readback {
                self.value = after.cloned();
            }
            if self.lose_reply {
                return Err(Failure::Uncertain);
            }
            Ok(())
        }
    }
    fn fixture() -> RuleSpec {
        RuleSpec {
            id: Uuid::from_u128(1),
            protocol: Protocol::Tcp,
            profile: Profile::Private,
            port: 9507,
            source: Source::PrivateNetwork("192.168.50.3".parse().unwrap(), 32),
            description: "Synthetic fixture".into(),
        }
    }
    #[test]
    fn owned_lifecycle_and_noop() {
        let (mut j, mut b) = (Memory::default(), Mock::default());
        let spec = fixture();
        let created = transact(&mut j, &mut b, &spec, Operation::Create)
            .unwrap()
            .unwrap();
        assert_eq!(j.value, Some(Record::Owned(created.clone())));
        assert_eq!(
            transact(&mut j, &mut b, &spec, Operation::Enable).unwrap(),
            Some(created)
        );
        assert_eq!(b.writes, 1);
        assert!(
            !transact(&mut j, &mut b, &spec, Operation::Disable)
                .unwrap()
                .unwrap()
                .enabled
        );
        assert!(
            transact(&mut j, &mut b, &spec, Operation::Enable)
                .unwrap()
                .unwrap()
                .enabled
        );
        assert_eq!(
            transact(&mut j, &mut b, &spec, Operation::Delete).unwrap(),
            None
        );
        assert_eq!(j.value, None);
        assert_eq!(b.value, None);
    }
    #[test]
    fn refuses_foreign_and_changed_rules() {
        let spec = fixture();
        let existing = RuleState {
            spec: spec.clone(),
            enabled: true,
        };
        let mut j = Memory::default();
        let mut b = Mock {
            value: Some(existing.clone()),
            ..Mock::default()
        };
        assert_eq!(
            transact(&mut j, &mut b, &spec, Operation::Delete),
            Err(Failure::Policy(Refusal::MissingOwnership))
        );
        j.value = Some(Record::Owned(existing));
        b.value.as_mut().unwrap().enabled = false;
        assert_eq!(
            transact(&mut j, &mut b, &spec, Operation::Delete),
            Err(Failure::Policy(Refusal::ChangedOrMissing))
        );
        assert_eq!(b.writes, 0);
    }
    #[test]
    fn no_write_before_durable_intent_or_complete_read() {
        let spec = fixture();
        let mut j = Memory {
            fail_at: Some(1),
            ..Memory::default()
        };
        let mut b = Mock::default();
        assert_eq!(
            transact(&mut j, &mut b, &spec, Operation::Create),
            Err(Failure::JournalUnavailable)
        );
        assert_eq!(b.writes, 0);
        b.read_failure = true;
        assert_eq!(
            transact(&mut j, &mut b, &spec, Operation::Create),
            Err(Failure::ReadUnavailable)
        );
        assert_eq!(b.writes, 0);
    }
    #[test]
    fn uncertain_reply_or_final_record_blocks_replay() {
        let spec = fixture();
        for lose_reply in [true, false] {
            let mut j = Memory {
                fail_at: if lose_reply { None } else { Some(2) },
                ..Memory::default()
            };
            let mut b = Mock {
                lose_reply,
                ..Mock::default()
            };
            assert_eq!(
                transact(&mut j, &mut b, &spec, Operation::Create),
                Err(Failure::Uncertain)
            );
            assert!(matches!(&j.value, Some(Record::Pending { .. })));
            assert_eq!(
                inspect_pending(&mut j, &mut b, spec.id).unwrap(),
                Some(RecoveryEvidence::AfterObserved)
            );
            assert_eq!(
                transact(&mut j, &mut b, &spec, Operation::Delete),
                Err(Failure::Uncertain)
            );
            assert_eq!(b.writes, 1);
        }
    }
    #[test]
    fn readback_mismatch_is_not_success() {
        let spec = fixture();
        let mut j = Memory::default();
        let mut b = Mock {
            wrong_readback: true,
            ..Mock::default()
        };
        assert_eq!(
            transact(&mut j, &mut b, &spec, Operation::Create),
            Err(Failure::Uncertain)
        );
        assert_eq!(
            inspect_pending(&mut j, &mut b, spec.id).unwrap(),
            Some(RecoveryEvidence::BeforeObserved)
        );
        b.read_failure = true;
        assert_eq!(
            inspect_pending(&mut j, &mut b, spec.id).unwrap(),
            Some(RecoveryEvidence::DifferentOrUnknown)
        );
        assert!(matches!(&j.value, Some(Record::Pending { .. })));
    }
}
