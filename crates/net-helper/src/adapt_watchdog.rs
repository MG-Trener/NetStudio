//! Pure, independently clocked temporary-IP watchdog. No native operations.
//! A future trusted helper supplies fresh OS observations and owns the
//! cleanup supervisor. UI claims are not observations and cannot extend time.
use crate::{Cleanup, Supervisor, Trial, TrialBackend};

pub const DAD_BUDGET_MS: u64 = 10_000;
pub const CONNECTIVITY_BUDGET_MS: u64 = 15_000;
pub const EVIDENCE_MAX_AGE_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dad {
    Tentative,
    Preferred,
    Duplicate,
    Invalid,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Unknown,
    Pass,
    Fail,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observation {
    /// Timestamp from helper monotonic clock, never from desktop.
    pub at_ms: u64,
    pub dad: Dad,
    pub adapter_and_baseline: Evidence,
    pub source_bound_route: Evidence,
    pub target: Evidence,
    pub critical_ssh: Evidence,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Expired,
    Cancelled,
    ClientLost,
    ClockInvalid,
    DadTimeout,
    DadConflict,
    AddressInvalid,
    ConfigurationChanged,
    RouteFailed,
    TargetFailed,
    CriticalSshFailed,
    ConnectivityTimeout,
    EvidenceStale,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    WaitingDad,
    CheckingConnectivity,
    Active,
    Finished { reason: Reason, cleanup: Cleanup },
}

/// Owns the existing supervisor, so cleanup is attempted once, including
/// normal Drop. Process kill/power loss still requires independently verified
/// finite OS lifetime; no claim of guaranteed rollback after process death.
pub struct Watchdog<B: TrialBackend> {
    supervisor: Supervisor<B>,
    phase: Phase,
    dad_deadline: u64,
    connectivity_deadline: Option<u64>,
    last_tick: u64,
    started_at: u64,
    last_observation: Option<u64>,
    critical_ssh_required: bool,
}

impl<B: TrialBackend> Watchdog<B> {
    pub fn begin(
        backend: B,
        trial: &Trial,
        now_ms: u64,
        critical_ssh_required: bool,
    ) -> Result<Self, &'static str> {
        let dad_deadline = now_ms.checked_add(DAD_BUDGET_MS).ok_or("Clock overflow")?;
        let supervisor = Supervisor::begin(backend, trial, now_ms)?;
        Ok(Self {
            supervisor,
            phase: Phase::WaitingDad,
            dad_deadline,
            connectivity_deadline: None,
            last_tick: now_ms,
            started_at: now_ms,
            last_observation: None,
            critical_ssh_required,
        })
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn remaining_ms(&self, now_ms: u64) -> u64 {
        if matches!(self.phase, Phase::Finished { .. }) || now_ms < self.last_tick {
            return 0;
        }
        self.supervisor.deadline_ms().saturating_sub(now_ms)
    }
    fn finish(&mut self, reason: Reason) -> Phase {
        if !matches!(self.phase, Phase::Finished { .. }) {
            self.phase = Phase::Finished {
                reason,
                cleanup: self.supervisor.stop(),
            };
        }
        self.phase
    }
    pub fn cancel(&mut self) -> Phase {
        self.finish(Reason::Cancelled)
    }
    pub fn client_lost(&mut self) -> Phase {
        self.finish(Reason::ClientLost)
    }

    /// Call on a bounded helper timer, including when there is no new
    /// observation. Old/repeated samples cannot refresh the evidence clock.
    /// Target checks must be explicitly authorized and source-bound; the
    /// watchdog itself never opens sockets or sends probes.
    pub fn tick(&mut self, now: u64, observation: Option<Observation>) -> Phase {
        if matches!(self.phase, Phase::Finished { .. }) {
            return self.phase;
        }
        if now < self.last_tick {
            return self.finish(Reason::ClockInvalid);
        }
        self.last_tick = now;
        if now >= self.supervisor.deadline_ms() {
            return self.finish(Reason::Expired);
        }
        if self.phase == Phase::WaitingDad && now >= self.dad_deadline {
            return self.finish(Reason::DadTimeout);
        }
        if self.phase == Phase::CheckingConnectivity
            && self.connectivity_deadline.is_some_and(|d| now >= d)
        {
            return self.finish(Reason::ConnectivityTimeout);
        }
        if let Some(o) = observation {
            if o.at_ms < self.started_at
                || o.at_ms > now
                || self.last_observation.is_some_and(|t| o.at_ms < t)
            {
                return self.finish(Reason::ClockInvalid);
            }
            if now - o.at_ms >= EVIDENCE_MAX_AGE_MS {
                return self.finish(Reason::EvidenceStale);
            }
            if self.last_observation != Some(o.at_ms) {
                self.last_observation = Some(o.at_ms);
                match o.dad {
                    Dad::Duplicate => return self.finish(Reason::DadConflict),
                    Dad::Invalid => return self.finish(Reason::AddressInvalid),
                    Dad::Tentative if self.phase != Phase::WaitingDad => {
                        return self.finish(Reason::AddressInvalid)
                    }
                    _ => {}
                }
                if o.adapter_and_baseline != Evidence::Pass {
                    return self.finish(Reason::ConfigurationChanged);
                }
                // Do not require or initiate connectivity before DAD passes.
                if o.dad == Dad::Preferred {
                    if self.phase == Phase::WaitingDad {
                        self.phase = Phase::CheckingConnectivity;
                        self.connectivity_deadline = Some(
                            now.saturating_add(CONNECTIVITY_BUDGET_MS)
                                .min(self.supervisor.deadline_ms()),
                        );
                    }
                    if o.source_bound_route == Evidence::Fail {
                        return self.finish(Reason::RouteFailed);
                    }
                    if o.target == Evidence::Fail {
                        return self.finish(Reason::TargetFailed);
                    }
                    if self.critical_ssh_required && o.critical_ssh == Evidence::Fail {
                        return self.finish(Reason::CriticalSshFailed);
                    }
                    let ready = o.source_bound_route == Evidence::Pass
                        && o.target == Evidence::Pass
                        && (!self.critical_ssh_required || o.critical_ssh == Evidence::Pass);
                    if ready {
                        self.phase = Phase::Active;
                    } else if self.phase == Phase::Active {
                        return self.finish(Reason::EvidenceStale);
                    }
                }
            }
        }
        if self
            .last_observation
            .is_some_and(|t| now - t >= EVIDENCE_MAX_AGE_MS)
        {
            return self.finish(Reason::EvidenceStale);
        }
        self.phase
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};
    struct Mock(Rc<Cell<u32>>, Cleanup);
    impl TrialBackend for Mock {
        type Receipt = ();
        fn create(&mut self, _: &Trial) -> Result<(), &'static str> {
            Ok(())
        }
        fn rollback(&mut self, _: &()) -> Cleanup {
            self.0.set(self.0.get() + 1);
            self.1
        }
    }
    fn begin(required: bool, cleanup: Cleanup) -> (Watchdog<Mock>, Rc<Cell<u32>>) {
        let count = Rc::new(Cell::new(0));
        let trial = Trial {
            adapter_guid: uuid::Uuid::from_u128(1),
            address: "192.168.50.10".parse().unwrap(),
            target: "192.168.50.3".parse().unwrap(),
            prefix: 24,
        };
        (
            Watchdog::begin(Mock(count.clone(), cleanup), &trial, 0, required).unwrap(),
            count,
        )
    }
    fn sample(at_ms: u64, dad: Dad) -> Observation {
        Observation {
            at_ms,
            dad,
            adapter_and_baseline: Evidence::Pass,
            source_bound_route: Evidence::Pass,
            target: Evidence::Pass,
            critical_ssh: Evidence::Pass,
        }
    }
    #[test]
    fn preferred_then_connectivity_then_active_and_fixed_expiry() {
        let (mut w, count) = begin(true, Cleanup::Removed);
        assert_eq!(
            w.tick(100, Some(sample(100, Dad::Tentative))),
            Phase::WaitingDad
        );
        let mut o = sample(200, Dad::Preferred);
        o.target = Evidence::Unknown;
        assert_eq!(w.tick(200, Some(o)), Phase::CheckingConnectivity);
        assert_eq!(
            w.tick(300, Some(sample(300, Dad::Preferred))),
            Phase::Active
        );
        assert_eq!(w.remaining_ms(300), 89_700);
        assert_eq!(
            w.tick(90_000, None),
            Phase::Finished {
                reason: Reason::Expired,
                cleanup: Cleanup::Removed
            }
        );
        assert_eq!(w.remaining_ms(90_000), 0);
        w.cancel();
        drop(w);
        assert_eq!(count.get(), 1);
    }
    #[test]
    fn duplicate_disconnect_and_failed_cleanup_are_terminal() {
        let (mut w, count) = begin(false, Cleanup::IdentityChanged);
        let terminal = Phase::Finished {
            reason: Reason::DadConflict,
            cleanup: Cleanup::IdentityChanged,
        };
        assert_eq!(w.tick(100, Some(sample(100, Dad::Duplicate))), terminal);
        assert_eq!(w.client_lost(), terminal);
        assert_eq!(count.get(), 1);
        let (mut w, count) = begin(false, Cleanup::Unknown);
        assert_eq!(
            w.client_lost(),
            Phase::Finished {
                reason: Reason::ClientLost,
                cleanup: Cleanup::Unknown
            }
        );
        drop(w);
        assert_eq!(count.get(), 1);
    }
    #[test]
    fn stale_repeated_sample_and_critical_ssh_loss() {
        let (mut w, _) = begin(true, Cleanup::Removed);
        let o = sample(100, Dad::Preferred);
        assert_eq!(w.tick(100, Some(o)), Phase::Active);
        assert_eq!(
            w.tick(5100, Some(o)),
            Phase::Finished {
                reason: Reason::EvidenceStale,
                cleanup: Cleanup::Removed
            }
        );
        let (mut w, _) = begin(true, Cleanup::Removed);
        let mut o = sample(100, Dad::Preferred);
        o.critical_ssh = Evidence::Fail;
        assert_eq!(
            w.tick(100, Some(o)),
            Phase::Finished {
                reason: Reason::CriticalSshFailed,
                cleanup: Cleanup::Removed
            }
        );
    }
    #[test]
    fn dad_and_connectivity_deadlines() {
        let (mut w, _) = begin(false, Cleanup::Removed);
        assert_eq!(
            w.tick(10_000, None),
            Phase::Finished {
                reason: Reason::DadTimeout,
                cleanup: Cleanup::Removed
            }
        );
        let (mut w, _) = begin(false, Cleanup::Removed);
        for t in [100, 4100, 8100, 12100] {
            let mut o = sample(t, Dad::Preferred);
            o.target = Evidence::Unknown;
            assert_eq!(w.tick(t, Some(o)), Phase::CheckingConnectivity);
        }
        assert_eq!(
            w.tick(15100, None),
            Phase::Finished {
                reason: Reason::ConnectivityTimeout,
                cleanup: Cleanup::Removed
            }
        );
    }
}
