//! Isolated Pktmon ownership/lifecycle model. No subprocess, file or network I/O.
//! Pktmon is system-global. Only independently verified native identity and
//! durable helper-owned intent may authorize stop or filter removal.
use netstudio_core::capture_plan::{prepare, Plan, Request};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Prepared,
    AddingFilter,
    FilterReady,
    Starting,
    Capturing,
    StopRequired,
    Stopping,
    FilterCleanupRequired,
    RemovingFilter,
    Finished,
    RecoveryRequired,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Verified,
    Foreign,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    AddOwnedFilter,
    StartCapture,
    StopOwnedCapture,
    RemoveOwnedFilter,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Invalid,
    Busy,
    Recovery,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub id: Uuid,
    pub filter: String,
    pub etl_basename: String,
}
impl Identity {
    fn new(id: Uuid) -> Self {
        Self {
            id,
            filter: format!("NS-{}", id.simple()),
            etl_basename: format!("{}.etl", id.simple()),
        }
    }
}
/// All evidence is produced by the trusted helper, not deserialized from UI.
/// Exact identity includes component/configuration and native session evidence;
/// a matching name or localized command output alone is insufficient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Baseline {
    pub exclusive_lock: bool,
    pub idle: Evidence,
    pub empty_filters: Evidence,
    pub component: Evidence,
    pub private_output: Evidence,
    pub watchdog_armed: bool,
    pub durable_intent: bool,
}
#[derive(Debug)]
pub struct Session {
    identity: Identity,
    plan: Plan,
    phase: Phase,
    duration_ms: u64,
    last_ms: u64,
    deadline: Option<u64>,
    action_deadline: Option<u64>,
    capture_verified: bool,
}
const ACTION_BUDGET_MS: u64 = 6_000;
impl Session {
    pub fn new(request: Request, now: u64) -> Result<Self, Failure> {
        let plan = prepare(request).map_err(|_| Failure::Invalid)?;
        let duration_ms = u64::from(plan.duration_seconds) * 1000;
        Ok(Self {
            identity: Identity::new(Uuid::new_v4()),
            plan,
            phase: Phase::Prepared,
            duration_ms,
            last_ms: now,
            deadline: None,
            action_deadline: None,
            capture_verified: false,
        })
    }
    pub fn identity(&self) -> &Identity {
        &self.identity
    }
    pub(crate) fn plan(&self) -> &Plan {
        &self.plan
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn capture_verified(&self) -> bool {
        self.capture_verified
    }
    pub fn deadline(&self) -> Option<u64> {
        self.deadline
    }
    fn recovery(&mut self) {
        self.phase = Phase::RecoveryRequired;
        self.action_deadline = None;
    }
    pub fn tick(&mut self, now: u64) -> Phase {
        use Phase::*;
        if matches!(self.phase, Finished | RecoveryRequired) {
            return self.phase;
        }
        if now < self.last_ms {
            self.recovery();
            return self.phase;
        }
        self.last_ms = now;
        if self.action_deadline.is_some_and(|d| now >= d) {
            self.recovery();
            return self.phase;
        }
        if self.deadline.is_some_and(|d| now >= d) {
            match self.phase {
                AddingFilter | Starting => self.recovery(),
                FilterReady => self.phase = FilterCleanupRequired,
                Capturing => self.phase = StopRequired,
                _ => {}
            }
        }
        self.phase
    }
    fn begin_action(&mut self, now: u64, phase: Phase) -> Result<(), Failure> {
        let Some(deadline) = now.checked_add(ACTION_BUDGET_MS) else {
            self.recovery();
            return Err(Failure::Recovery);
        };
        self.action_deadline = Some(deadline);
        self.phase = phase;
        Ok(())
    }
    /// Durable intent must already exist before returning an action.
    /// The action is a typed enum, never arbitrary command arguments.
    pub fn arm(&mut self, now: u64, baseline: Baseline) -> Result<Action, Failure> {
        self.tick(now);
        if self.phase != Phase::Prepared {
            return Err(Failure::Busy);
        }
        if !baseline.exclusive_lock
            || !baseline.watchdog_armed
            || !baseline.durable_intent
            || [
                baseline.idle,
                baseline.empty_filters,
                baseline.component,
                baseline.private_output,
            ]
            .iter()
            .any(|e| *e != Evidence::Verified)
        {
            return Err(Failure::Invalid);
        }
        self.deadline = Some(now.checked_add(self.duration_ms).ok_or(Failure::Invalid)?);
        self.begin_action(now, Phase::AddingFilter)?;
        Ok(Action::AddOwnedFilter)
    }
    /// Native readback must verify the exact sole owned filter and idle capture.
    pub fn filter_added(
        &mut self,
        now: u64,
        filter: Evidence,
        idle: Evidence,
    ) -> Result<(), Failure> {
        self.tick(now);
        if self.phase != Phase::AddingFilter {
            return Err(Failure::Recovery);
        }
        if filter != Evidence::Verified || idle != Evidence::Verified {
            self.recovery();
            return Err(Failure::Recovery);
        }
        self.action_deadline = None;
        self.phase = Phase::FilterReady;
        Ok(())
    }
    pub fn start(
        &mut self,
        now: u64,
        filter: Evidence,
        idle: Evidence,
        component: Evidence,
    ) -> Result<Action, Failure> {
        self.tick(now);
        if self.phase != Phase::FilterReady {
            return Err(Failure::Invalid);
        }
        if [filter, idle, component]
            .iter()
            .any(|e| *e != Evidence::Verified)
        {
            self.recovery();
            return Err(Failure::Recovery);
        }
        self.begin_action(now, Phase::Starting)?;
        Ok(Action::StartCapture)
    }
    pub fn started(
        &mut self,
        now: u64,
        session: Evidence,
        filter: Evidence,
    ) -> Result<(), Failure> {
        self.tick(now);
        if self.phase != Phase::Starting {
            return Err(Failure::Recovery);
        }
        if session != Evidence::Verified || filter != Evidence::Verified {
            self.recovery();
            return Err(Failure::Recovery);
        }
        self.action_deadline = None;
        self.capture_verified = true;
        self.phase = Phase::Capturing;
        Ok(())
    }
    /// A disconnect or explicit stop never implies ownership.
    pub fn stop_requested(&mut self, now: u64) -> Phase {
        use Phase::*;
        self.tick(now);
        match self.phase {
            Prepared => self.phase = Finished,
            AddingFilter | Starting => self.recovery(),
            FilterReady => self.phase = FilterCleanupRequired,
            Capturing => self.phase = StopRequired,
            _ => {}
        }
        self.phase
    }
    pub fn stop(
        &mut self,
        now: u64,
        session: Evidence,
        filter: Evidence,
    ) -> Result<Action, Failure> {
        self.tick(now);
        if self.phase != Phase::StopRequired {
            return Err(Failure::Invalid);
        }
        if session != Evidence::Verified || filter != Evidence::Verified {
            self.recovery();
            return Err(Failure::Recovery);
        }
        self.begin_action(now, Phase::Stopping)?;
        Ok(Action::StopOwnedCapture)
    }
    pub fn stopped(&mut self, now: u64, idle: Evidence, filter: Evidence) -> Result<(), Failure> {
        self.tick(now);
        if self.phase != Phase::Stopping {
            return Err(Failure::Recovery);
        }
        if idle != Evidence::Verified || filter != Evidence::Verified {
            self.recovery();
            return Err(Failure::Recovery);
        }
        self.action_deadline = None;
        self.phase = Phase::FilterCleanupRequired;
        Ok(())
    }
    pub fn remove_filter(
        &mut self,
        now: u64,
        idle: Evidence,
        filter: Evidence,
    ) -> Result<Action, Failure> {
        self.tick(now);
        if self.phase != Phase::FilterCleanupRequired {
            return Err(Failure::Invalid);
        }
        if idle != Evidence::Verified || filter != Evidence::Verified {
            self.recovery();
            return Err(Failure::Recovery);
        }
        self.begin_action(now, Phase::RemovingFilter)?;
        Ok(Action::RemoveOwnedFilter)
    }
    pub fn removed(&mut self, now: u64, idle: Evidence, empty: Evidence) -> Result<(), Failure> {
        self.tick(now);
        if self.phase != Phase::RemovingFilter {
            return Err(Failure::Recovery);
        }
        if idle != Evidence::Verified || empty != Evidence::Verified {
            self.recovery();
            return Err(Failure::Recovery);
        }
        self.action_deadline = None;
        self.phase = Phase::Finished;
        Ok(())
    }
    pub fn uncertain(&mut self) {
        if self.phase != Phase::Finished {
            self.recovery();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use netstudio_core::capture_plan::Protocol;
    use Evidence::Verified as V;
    fn session() -> Session {
        Session::new(
            Request {
                component_id: 4,
                target: "192.0.2.10".parse().unwrap(),
                protocol: Protocol::Tcp,
                port: Some(9507),
                duration_seconds: 30,
                file_size_mb: 16,
                packet_bytes: 128,
                authorized: true,
            },
            0,
        )
        .unwrap()
    }
    fn baseline() -> Baseline {
        Baseline {
            exclusive_lock: true,
            idle: V,
            empty_filters: V,
            component: V,
            private_output: V,
            watchdog_armed: true,
            durable_intent: true,
        }
    }
    fn active() -> Session {
        let mut s = session();
        assert_eq!(s.arm(0, baseline()), Ok(Action::AddOwnedFilter));
        s.filter_added(1, V, V).unwrap();
        assert_eq!(s.start(2, V, V, V), Ok(Action::StartCapture));
        s.started(3, V, V).unwrap();
        s
    }
    #[test]
    fn exact_owned_lifecycle() {
        let mut s = active();
        assert_eq!(s.tick(30000), Phase::StopRequired);
        assert_eq!(s.stop(30001, V, V), Ok(Action::StopOwnedCapture));
        s.stopped(30002, V, V).unwrap();
        assert_eq!(s.remove_filter(30003, V, V), Ok(Action::RemoveOwnedFilter));
        s.removed(30004, V, V).unwrap();
        assert_eq!(s.phase(), Phase::Finished);
        assert!(s.stop(30005, V, V).is_err());
    }
    #[test]
    fn refuses_foreign_or_unverified_state() {
        let mut s = session();
        let mut b = baseline();
        b.empty_filters = Evidence::Foreign;
        assert!(s.arm(0, b).is_err());
        b = baseline();
        b.durable_intent = false;
        assert!(s.arm(0, b).is_err());
        let mut s = active();
        s.stop_requested(4);
        assert_eq!(s.stop(5, Evidence::Unknown, V), Err(Failure::Recovery));
        assert_eq!(s.phase(), Phase::RecoveryRequired);
    }
    #[test]
    fn timeout_and_disconnect_never_replay_unknown_actions() {
        let mut s = session();
        s.arm(0, baseline()).unwrap();
        assert_eq!(s.tick(6000), Phase::RecoveryRequired);
        assert!(s.filter_added(6001, V, V).is_err());
        let mut s = session();
        s.arm(0, baseline()).unwrap();
        s.filter_added(1, V, V).unwrap();
        assert_eq!(s.stop_requested(2), Phase::FilterCleanupRequired);
        assert_eq!(s.remove_filter(3, V, V), Ok(Action::RemoveOwnedFilter));
        assert_eq!(s.tick(6003), Phase::RecoveryRequired);
        let mut s = active();
        assert_eq!(s.tick(2), Phase::RecoveryRequired);
    }
    #[test]
    fn filter_and_capture_names_are_unique() {
        let a = session();
        let b = session();
        assert_ne!(a.identity(), b.identity());
        assert!(a.identity().etl_basename.ends_with(".etl"));
    }
}
