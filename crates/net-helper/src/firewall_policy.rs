//! Pure lifecycle guard for a future trusted firewall helper.
//! No Windows API, persistence, elevation or IPC is implemented here.
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Tcp,
    Udp,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    Domain,
    Private,
    Public,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    LocalSubnet,
    PrivateNetwork(Ipv4Addr, u8),
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuleSpec {
    pub id: Uuid,
    pub protocol: Protocol,
    pub profile: Profile,
    pub port: u16,
    pub source: Source,
    pub description: String,
}
impl RuleSpec {
    pub fn validate(&self) -> bool {
        if self.id.is_nil()
            || self.port == 0
            || self.description.trim().is_empty()
            || self.description.len() > 128
            || self.description.chars().any(char::is_control)
        {
            return false;
        }
        match &self.source {
            Source::LocalSubnet => true,
            Source::PrivateNetwork(ip, prefix) => {
                (24..=32).contains(prefix)
                    && ip.is_private()
                    && (u32::from(*ip) & !(u32::MAX << (32 - *prefix))) == 0
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuleState {
    pub spec: RuleSpec,
    pub enabled: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Create,
    Enable,
    Disable,
    Delete,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    InvalidSpec,
    MissingOwnership,
    ExistingRule,
    ChangedOrMissing,
    UncertainPreviousOperation,
}

/// The caller must obtain owned from a trusted helper-owned receipt store,
/// never from a UI claim, display name, UUID prefix or ordinary policy read.
/// observed represents an exact readback of all enforced rule conditions;
/// incomplete or ambiguous reads must be rejected before calling this guard.
/// The result is a desired state, not an instruction to a live OS.
pub fn desired_state(
    spec: &RuleSpec,
    operation: Operation,
    owned: Option<&RuleState>,
    observed: Option<&RuleState>,
    previous_uncertain: bool,
) -> Result<Option<RuleState>, Refusal> {
    if previous_uncertain {
        return Err(Refusal::UncertainPreviousOperation);
    }
    if !spec.validate() {
        return Err(Refusal::InvalidSpec);
    }
    if operation == Operation::Create {
        if owned.is_some() || observed.is_some() {
            return Err(Refusal::ExistingRule);
        }
        return Ok(Some(RuleState {
            spec: spec.clone(),
            enabled: true,
        }));
    }
    let owned = owned.ok_or(Refusal::MissingOwnership)?;
    if &owned.spec != spec || observed != Some(owned) {
        return Err(Refusal::ChangedOrMissing);
    }
    match operation {
        Operation::Enable | Operation::Disable => Ok(Some(RuleState {
            spec: spec.clone(),
            enabled: operation == Operation::Enable,
        })),
        Operation::Delete => Ok(None),
        Operation::Create => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> RuleSpec {
        RuleSpec {
            id: Uuid::from_u128(1),
            protocol: Protocol::Tcp,
            profile: Profile::Private,
            port: 9507,
            source: Source::PrivateNetwork("192.168.50.0".parse().unwrap(), 24),
            description: "Synthetic analyzer".into(),
        }
    }

    #[test]
    fn create_disable_enable_delete_in_memory() {
        let spec = fixture();
        let created = desired_state(&spec, Operation::Create, None, None, false)
            .unwrap()
            .unwrap();
        let disabled = desired_state(
            &spec,
            Operation::Disable,
            Some(&created),
            Some(&created),
            false,
        )
        .unwrap()
        .unwrap();
        assert!(!disabled.enabled);
        let enabled = desired_state(
            &spec,
            Operation::Enable,
            Some(&disabled),
            Some(&disabled),
            false,
        )
        .unwrap()
        .unwrap();
        assert!(enabled.enabled);
        assert_eq!(
            desired_state(
                &spec,
                Operation::Delete,
                Some(&enabled),
                Some(&enabled),
                false
            ),
            Ok(None)
        );
    }

    #[test]
    fn refuses_foreign_changed_and_uncertain_rules() {
        let spec = fixture();
        let current = RuleState {
            spec: spec.clone(),
            enabled: true,
        };
        assert_eq!(
            desired_state(&spec, Operation::Delete, None, Some(&current), false),
            Err(Refusal::MissingOwnership)
        );
        assert_eq!(
            desired_state(&spec, Operation::Create, None, Some(&current), false),
            Err(Refusal::ExistingRule)
        );
        let changed = RuleState {
            enabled: false,
            ..current.clone()
        };
        assert_eq!(
            desired_state(
                &spec,
                Operation::Disable,
                Some(&current),
                Some(&changed),
                false
            ),
            Err(Refusal::ChangedOrMissing)
        );
        assert_eq!(
            desired_state(&spec, Operation::Create, None, None, true),
            Err(Refusal::UncertainPreviousOperation)
        );
    }

    #[test]
    fn rejects_overbroad_sources() {
        let mut spec = fixture();
        spec.source = Source::PrivateNetwork("192.168.0.0".parse().unwrap(), 16);
        assert!(!spec.validate());
        spec.source = Source::PrivateNetwork("192.168.50.3".parse().unwrap(), 24);
        assert!(!spec.validate());
        spec.source = Source::PrivateNetwork("8.8.8.8".parse().unwrap(), 32);
        assert!(!spec.validate());
    }
}
