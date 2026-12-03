//! Bounded, versioned request syntax for a future elevated firewall helper.
//! A valid request is NOT authenticated, authorized or applied. No caller
//! can assert ownership, observed state, elevation, paths or shell commands.
use crate::firewall_policy::{Profile, Protocol, RuleSpec, Source};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_FRAME: usize = 4096;
pub const VERSION: u16 = 1;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Envelope {
    pub version: u16,
    pub request_id: Uuid,
    pub request: Request,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Create {
        protocol: Protocol,
        profile: Profile,
        port: u16,
        source: Source,
        description: String,
    },
    Enable {
        id: Uuid,
    },
    Disable {
        id: Uuid,
    },
    Delete {
        id: Uuid,
    },
    InspectPending {
        id: Uuid,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidFrame {
    Size,
    Syntax,
    Version,
    Identity,
    Scope,
}

impl Request {
    fn validate(&self) -> Result<(), InvalidFrame> {
        match self {
            Self::Create {
                protocol,
                profile,
                port,
                source,
                description,
            } => {
                // Validate against exactly the existing policy. This constant
                // ID is a validation placeholder, never an ownership receipt.
                let spec = RuleSpec {
                    id: Uuid::from_u128(1),
                    protocol: *protocol,
                    profile: *profile,
                    port: *port,
                    source: source.clone(),
                    description: description.clone(),
                };
                if !spec.validate() {
                    return Err(InvalidFrame::Scope);
                }
            }
            Self::Enable { id }
            | Self::Disable { id }
            | Self::Delete { id }
            | Self::InspectPending { id } => {
                if id.is_nil() {
                    return Err(InvalidFrame::Identity);
                }
            }
        }
        Ok(())
    }
}

pub fn decode(bytes: &[u8]) -> Result<Envelope, InvalidFrame> {
    if bytes.is_empty() || bytes.len() > MAX_FRAME {
        return Err(InvalidFrame::Size);
    }
    let frame: Envelope = serde_json::from_slice(bytes).map_err(|_| InvalidFrame::Syntax)?;
    if frame.version != VERSION {
        return Err(InvalidFrame::Version);
    }
    if frame.request_id.is_nil() {
        return Err(InvalidFrame::Identity);
    }
    frame.request.validate()?;
    Ok(frame)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReply {
    pub version: u16,
    pub request_id: Option<Uuid>,
    pub valid: bool,
    pub applied: bool,
    pub code: &'static str,
}
impl ValidationReply {
    pub fn refused() -> Self {
        Self {
            version: VERSION,
            request_id: None,
            valid: false,
            applied: false,
            code: "invalid_frame",
        }
    }
}

pub fn validate_frame(bytes: &[u8]) -> ValidationReply {
    match decode(bytes) {
        Ok(frame) => ValidationReply {
            version: VERSION,
            request_id: Some(frame.request_id),
            valid: true,
            applied: false,
            code: "validation_only",
        },
        Err(_) => ValidationReply::refused(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn frame(request: serde_json::Value) -> serde_json::Value {
        json!({"version":1,"requestId":"00112233-4455-6677-8899-aabbccddeeff","request":request})
    }
    fn create() -> serde_json::Value {
        json!({"operation":"create","protocol":"tcp","profile":"private","port":9507,
            "source":{"private_network":["192.168.50.3",32]},"description":"Synthetic fixture"})
    }
    #[test]
    fn narrow_create_and_id_only_existing_rule() {
        let bytes = serde_json::to_vec(&frame(create())).unwrap();
        assert!(decode(&bytes).is_ok());
        let result = validate_frame(&bytes);
        assert!(result.valid);
        assert!(!result.applied);
        for op in ["enable", "disable", "delete", "inspect_pending"] {
            let bytes = serde_json::to_vec(&frame(
                json!({"operation":op,"id":"00112233-4455-6677-8899-aabbccddeeff"}),
            ))
            .unwrap();
            assert!(decode(&bytes).is_ok());
        }
    }
    #[test]
    fn refuses_extra_fields_commands_wildcards_and_bad_versions() {
        for request in [
            json!({"operation":"run","command":"anything"}),
            json!({"operation":"delete","id":"00000000-0000-0000-0000-000000000000"}),
            json!({"operation":"delete","id":"00112233-4455-6677-8899-aabbccddeeff","owned":true}),
            json!({"operation":"create","protocol":"tcp","profile":"private","port":9507,
                "source":{"private_network":["0.0.0.0",0]},"description":"fixture"}),
        ] {
            assert!(decode(&serde_json::to_vec(&frame(request)).unwrap()).is_err());
        }
        let mut v = frame(create());
        v["version"] = json!(2);
        assert!(decode(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v = frame(create());
        v["elevated"] = json!(true);
        assert!(decode(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v = frame(create());
        v["request"]["id"] = json!("00112233-4455-6677-8899-aabbccddeeff");
        assert!(decode(&serde_json::to_vec(&v).unwrap()).is_err());
        assert!(decode(&vec![b' '; MAX_FRAME + 1]).is_err());
        assert!(decode(b"{}{}").is_err());
    }
}
