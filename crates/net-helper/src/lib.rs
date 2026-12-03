//! Isolated helper prototype. Default executable is simulation-only.
//! No privileged IPC and no trusted installation are implemented.
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use uuid::Uuid;

pub mod adapt_connectivity;
pub mod adapt_preflight;
pub mod adapt_replacement;
pub mod adapt_replacement_journal;
pub mod adapt_watchdog;
pub mod firewall_guard;
pub mod firewall_journal;
pub mod firewall_native_plan;
pub mod firewall_policy;
pub mod firewall_protocol;
pub mod firewall_transaction;
pub mod pktmon_command;
pub mod pktmon_files;
pub mod pktmon_journal;
pub mod pktmon_session;

pub const LEASE_SECONDS: u32 = 90;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Trial {
    pub adapter_guid: Uuid,
    pub address: Ipv4Addr,
    pub target: Ipv4Addr,
    pub prefix: u8,
}

impl Trial {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.adapter_guid.is_nil()
            || !(24..=30).contains(&self.prefix)
            || !self.address.is_private()
            || !self.target.is_private()
            || self.address == self.target
        {
            return Err("Private distinct IPv4 hosts, GUID and /24–/30 required");
        }
        let mask = u32::MAX << (32 - self.prefix);
        let a = u32::from(self.address);
        let t = u32::from(self.target);
        let net = a & mask;
        let end = net | !mask;
        if t & mask != net || a == net || a == end || t == net || t == end {
            return Err("Both addresses must be usable hosts in the same subnet");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cleanup {
    Removed,
    Absent,
    IdentityChanged,
    Unknown,
}

pub trait TrialBackend {
    type Receipt;
    fn create(&mut self, trial: &Trial) -> Result<Self::Receipt, &'static str>;
    fn rollback(&mut self, receipt: &Self::Receipt) -> Cleanup;
}

/// A lease always expires, even if the UI asks to keep it. There is no
/// permanent-commit path in this prototype. Backend must separately enforce
/// finite OS lifetime and establish ownership before returning a receipt.
pub struct Supervisor<B: TrialBackend> {
    backend: B,
    receipt: Option<B::Receipt>,
    deadline_ms: u64,
    last_ms: u64,
    result: Option<Cleanup>,
}
impl<B: TrialBackend> Supervisor<B> {
    pub fn begin(mut backend: B, trial: &Trial, now_ms: u64) -> Result<Self, &'static str> {
        trial.validate()?;
        let deadline_ms = now_ms
            .checked_add(u64::from(LEASE_SECONDS) * 1000)
            .ok_or("Clock overflow")?;
        let receipt = backend.create(trial)?;
        Ok(Self {
            backend,
            receipt: Some(receipt),
            deadline_ms,
            last_ms: now_ms,
            result: None,
        })
    }
    pub fn deadline_ms(&self) -> u64 {
        self.deadline_ms
    }
    pub fn tick(&mut self, now_ms: u64) -> Option<Cleanup> {
        if now_ms < self.last_ms || now_ms >= self.deadline_ms {
            return Some(self.stop());
        }
        self.last_ms = now_ms;
        self.result
    }
    pub fn stop(&mut self) -> Cleanup {
        if let Some(r) = self.receipt.take() {
            self.result = Some(self.backend.rollback(&r));
        }
        self.result.unwrap_or(Cleanup::Unknown)
    }
}
impl<B: TrialBackend> Drop for Supervisor<B> {
    fn drop(&mut self) {
        if self.receipt.is_some() {
            let _ = self.stop();
        }
    }
}

#[cfg(all(windows, feature = "native-lab"))]
pub mod native;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};
    struct Mock(Rc<Cell<usize>>, Cleanup);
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
    fn fixture() -> Trial {
        Trial {
            adapter_guid: Uuid::from_u128(1),
            address: "192.168.50.10".parse().unwrap(),
            target: "192.168.50.3".parse().unwrap(),
            prefix: 24,
        }
    }
    #[test]
    fn deadline_cannot_be_extended() {
        let count = Rc::new(Cell::new(0));
        let mut t =
            Supervisor::begin(Mock(count.clone(), Cleanup::Removed), &fixture(), 100).unwrap();
        assert_eq!(t.deadline_ms(), 90_100);
        assert_eq!(t.tick(90_099), None);
        assert_eq!(t.tick(90_100), Some(Cleanup::Removed));
        assert_eq!(t.stop(), Cleanup::Removed);
        drop(t);
        assert_eq!(count.get(), 1);
    }
    #[test]
    fn disconnect_cleanup_and_uncertain_result() {
        let count = Rc::new(Cell::new(0));
        let mut t = Supervisor::begin(Mock(count.clone(), Cleanup::IdentityChanged), &fixture(), 0)
            .unwrap();
        assert_eq!(t.stop(), Cleanup::IdentityChanged);
        assert_eq!(count.get(), 1);
        let _t = Supervisor::begin(Mock(count.clone(), Cleanup::Unknown), &fixture(), 0).unwrap();
    }
    #[test]
    fn invalid_scope_never_creates() {
        let mut r = fixture();
        r.target = "8.8.8.8".parse().unwrap();
        assert!(r.validate().is_err());
        r = fixture();
        r.address = "192.168.50.255".parse().unwrap();
        assert!(r.validate().is_err());
        r = fixture();
        r.target = "192.168.51.3".parse().unwrap();
        assert!(r.validate().is_err());
    }
}
