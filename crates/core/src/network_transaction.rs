//! Pure transaction protocol for a future trusted privileged helper.
//! It does not perform OS changes or run a watchdog.
//! All timestamps must originate from the same monotonic clock in that helper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Prepared,
    Armed,
    Applying,
    Verifying,
    AwaitingConfirmation,
    ConfirmRequested,
    RollbackRequired,
    Confirmed,
    RolledBack,
    RecoveryRequired,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    WatchdogArmed {
        deadline_ms: u64,
    },
    BeginApply,
    Applied,
    Verified {
        address_preferred: bool,
        route_ok: bool,
        target_ok: bool,
        critical_ssh_ok: bool,
    },
    UserConfirm,
    WatchdogCommitAcknowledged,
    UiLost,
    Failure,
    UserRollback,
    RollbackVerified,
    RollbackFailed,
    Tick,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidTransition;

#[derive(Clone, Debug)]
pub struct Transaction {
    phase: Phase,
    deadline_ms: Option<u64>,
    ssh_required: bool,
    last_ms: u64,
}
impl Transaction {
    pub fn new(ssh_required: bool, now_ms: u64) -> Self {
        Self {
            phase: Phase::Prepared,
            deadline_ms: None,
            ssh_required,
            last_ms: now_ms,
        }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn deadline_ms(&self) -> Option<u64> {
        self.deadline_ms
    }

    pub fn advance(&mut self, now_ms: u64, event: Event) -> Result<Phase, InvalidTransition> {
        use Event::*;
        use Phase::*;
        if now_ms < self.last_ms {
            return Err(InvalidTransition);
        }
        self.last_ms = now_ms;
        if matches!(self.phase, Confirmed | RolledBack | RecoveryRequired) {
            return Err(InvalidTransition);
        }
        // A deadline must never be extended by UI traffic, verification, or confirmation.
        if self.deadline_ms.is_some_and(|deadline| now_ms >= deadline)
            && !matches!(self.phase, RollbackRequired)
        {
            self.phase = RollbackRequired;
        }
        if self.phase == RollbackRequired {
            return match event {
                RollbackVerified => {
                    self.phase = RolledBack;
                    Ok(self.phase)
                }
                RollbackFailed => {
                    self.phase = RecoveryRequired;
                    Ok(self.phase)
                }
                Tick | UiLost | Failure | UserRollback => Ok(self.phase),
                _ => Err(InvalidTransition),
            };
        }
        let next = match (self.phase, event) {
            (Prepared, WatchdogArmed { deadline_ms })
                if (60_000..=120_000).contains(&deadline_ms.saturating_sub(now_ms)) =>
            {
                self.deadline_ms = Some(deadline_ms);
                Armed
            }
            (Armed, BeginApply) => Applying,
            (Applying, Applied) => Verifying,
            (
                Verifying,
                Verified {
                    address_preferred,
                    route_ok,
                    target_ok,
                    critical_ssh_ok,
                },
            ) => {
                if address_preferred
                    && route_ok
                    && target_ok
                    && (!self.ssh_required || critical_ssh_ok)
                {
                    AwaitingConfirmation
                } else {
                    RollbackRequired
                }
            }
            (AwaitingConfirmation, UserConfirm) => ConfirmRequested,
            (ConfirmRequested, WatchdogCommitAcknowledged) => Confirmed,
            (Prepared, UiLost | Failure | UserRollback) => RolledBack, // no mutation was permitted
            (_, UiLost | Failure | UserRollback) => RollbackRequired,
            (_, Tick) => self.phase,
            _ => return Err(InvalidTransition),
        };
        self.phase = next;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::{Event::*, Phase, Transaction};
    #[test]
    fn requires_armed_watchdog_and_verified_commit() {
        let mut tx = Transaction::new(true, 0);
        assert!(tx.advance(0, BeginApply).is_err());
        assert!(tx
            .advance(
                0,
                WatchdogArmed {
                    deadline_ms: 59_999
                }
            )
            .is_err());
        assert_eq!(
            tx.advance(
                0,
                WatchdogArmed {
                    deadline_ms: 90_000
                }
            )
            .unwrap(),
            Phase::Armed
        );
        tx.advance(1, BeginApply).unwrap();
        tx.advance(2, Applied).unwrap();
        assert!(tx.advance(3, UserConfirm).is_err());
        tx.advance(
            4,
            Verified {
                address_preferred: true,
                route_ok: true,
                target_ok: true,
                critical_ssh_ok: true,
            },
        )
        .unwrap();
        assert_eq!(tx.advance(5, UserConfirm).unwrap(), Phase::ConfirmRequested);
        assert_eq!(
            tx.advance(6, WatchdogCommitAcknowledged).unwrap(),
            Phase::Confirmed
        );
    }
    #[test]
    fn expiry_wins_over_confirm_and_never_claims_restoration() {
        let mut tx = Transaction::new(false, 0);
        tx.advance(
            0,
            WatchdogArmed {
                deadline_ms: 60_000,
            },
        )
        .unwrap();
        tx.advance(1, BeginApply).unwrap();
        tx.advance(2, Applied).unwrap();
        tx.advance(
            3,
            Verified {
                address_preferred: true,
                route_ok: true,
                target_ok: true,
                critical_ssh_ok: false,
            },
        )
        .unwrap();
        tx.advance(4, UserConfirm).unwrap();
        assert!(tx.advance(60_000, WatchdogCommitAcknowledged).is_err());
        assert_eq!(tx.phase(), Phase::RollbackRequired);
        assert_eq!(
            tx.advance(60_001, RollbackFailed).unwrap(),
            Phase::RecoveryRequired
        );
    }
    #[test]
    fn loss_and_failed_ssh_require_rollback() {
        let mut tx = Transaction::new(true, 0);
        tx.advance(
            0,
            WatchdogArmed {
                deadline_ms: 90_000,
            },
        )
        .unwrap();
        tx.advance(1, BeginApply).unwrap();
        tx.advance(2, Applied).unwrap();
        assert_eq!(
            tx.advance(
                3,
                Verified {
                    address_preferred: true,
                    route_ok: true,
                    target_ok: true,
                    critical_ssh_ok: false
                }
            )
            .unwrap(),
            Phase::RollbackRequired
        );
        assert_eq!(tx.advance(4, RollbackVerified).unwrap(), Phase::RolledBack);
        let mut tx = Transaction::new(false, 0);
        tx.advance(
            0,
            WatchdogArmed {
                deadline_ms: 90_000,
            },
        )
        .unwrap();
        assert_eq!(tx.advance(1, UiLost).unwrap(), Phase::RollbackRequired);
    }
}
