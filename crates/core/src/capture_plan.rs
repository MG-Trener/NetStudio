//! Pure Pktmon capture preparation and ownership guard. No native operations.
use crate::ErrorDto;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Any,
    Tcp,
    Udp,
    Icmp,
    Icmpv6,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub component_id: u32,
    pub target: IpAddr,
    pub protocol: Protocol,
    pub port: Option<u16>,
    pub duration_seconds: u16,
    pub file_size_mb: u16,
    pub packet_bytes: u16,
    pub authorized: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub component_id: u32,
    pub target: String,
    pub protocol: Protocol,
    pub port: Option<u16>,
    pub duration_seconds: u16,
    pub file_size_mb: u16,
    pub packet_bytes: u16,
    pub log_mode: &'static str,
    pub filter_arguments: Vec<String>,
    pub capture_arguments: Vec<String>,
    pub start_available: bool,
    pub blockers: Vec<&'static str>,
}

pub fn prepare(request: Request) -> Result<Plan, ErrorDto> {
    if !request.authorized {
        return Err(ErrorDto::validation(
            "Confirm authorization for the selected capture target",
        ));
    }
    if request.component_id == 0
        || !(5..=120).contains(&request.duration_seconds)
        || !(1..=64).contains(&request.file_size_mb)
        || !matches!(request.packet_bytes, 128 | 256 | 512 | 1024 | 1514)
    {
        return Err(ErrorDto::validation(
            "Select a component, 5-120 seconds, 1-64 MB and supported packet length",
        ));
    }
    let ip = request.target;
    if ip.is_unspecified()
        || ip.is_multicast()
        || matches!(ip, IpAddr::V4(v) if v.is_broadcast())
        || matches!(ip, IpAddr::V6(v) if v.to_ipv4_mapped().is_some())
    {
        return Err(ErrorDto::validation(
            "Select an explicit unicast IP address",
        ));
    }
    if request.port == Some(0)
        || (request.port.is_some() && !matches!(request.protocol, Protocol::Tcp | Protocol::Udp))
        || matches!(
            (ip, request.protocol),
            (IpAddr::V4(_), Protocol::Icmpv6) | (IpAddr::V6(_), Protocol::Icmp)
        )
    {
        return Err(ErrorDto::validation(
            "Port requires TCP/UDP; ICMP protocol must match IP family",
        ));
    }

    // This is a preview only. The helper must generate unique filter/file names
    // itself, verify the current component and revalidate the full request.
    let mut filter_arguments = vec![
        "filter".into(),
        "add".into(),
        "<owned-filter>".into(),
        "-i".into(),
        ip.to_string(),
    ];
    let protocol = match request.protocol {
        Protocol::Any => None,
        Protocol::Tcp => Some("TCP"),
        Protocol::Udp => Some("UDP"),
        Protocol::Icmp => Some("ICMP"),
        Protocol::Icmpv6 => Some("ICMPv6"),
    };
    if let Some(protocol) = protocol {
        filter_arguments.extend(["-t".into(), protocol.into()]);
    }
    if let Some(port) = request.port {
        filter_arguments.extend(["-p".into(), port.to_string()]);
    }
    let capture_arguments = vec![
        "start".into(),
        "--capture".into(),
        "--comp".into(),
        request.component_id.to_string(),
        "--pkt-size".into(),
        request.packet_bytes.to_string(),
        "--file-name".into(),
        "<owned-etl>".into(),
        "--file-size".into(),
        request.file_size_mb.to_string(),
        "--log-mode".into(),
        "circular".into(),
    ];
    Ok(Plan {
        component_id: request.component_id,
        target: ip.to_string(),
        protocol: request.protocol,
        port: request.port,
        duration_seconds: request.duration_seconds,
        file_size_mb: request.file_size_mb,
        packet_bytes: request.packet_bytes,
        log_mode: "circular",
        filter_arguments,
        capture_arguments,
        start_available: false,
        blockers: vec![
            "trusted_helper_missing",
            "component_not_verified",
            "global_ownership_not_verified",
            "independent_deadline_not_verified",
        ],
    })
}

// Future helper-only model. No IPC accepts ownership assertions or timestamps.
// The helper must independently acquire global exclusivity, verify an empty
// baseline, generate a receipt, and arm a watchdog before enabling mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Prepared,
    Armed,
    Starting,
    Capturing,
    StopRequired,
    Stopping,
    Stopped,
    RecoveryRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Arm {
        exclusive: bool,
        idle_verified: bool,
        filters_empty: bool,
        component_verified: bool,
        watchdog_armed: bool,
    },
    Begin,
    StartVerified,
    StopRequested,
    UiLost,
    Tick,
    BeginStop {
        ownership_verified: bool,
    },
    StopVerified {
        idle_verified: bool,
        owned_filter_removed: bool,
    },
    Uncertain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidTransition;

#[derive(Debug)]
pub struct Lifecycle {
    phase: Phase,
    last_ms: u64,
    duration_ms: u64,
    deadline_ms: Option<u64>,
}

impl Lifecycle {
    pub fn new(duration_seconds: u16, now_ms: u64) -> Result<Self, InvalidTransition> {
        if !(5..=120).contains(&duration_seconds) {
            return Err(InvalidTransition);
        }
        Ok(Self {
            phase: Phase::Prepared,
            last_ms: now_ms,
            duration_ms: u64::from(duration_seconds) * 1000,
            deadline_ms: None,
        })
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
        if now_ms < self.last_ms || matches!(self.phase, Stopped | RecoveryRequired) {
            return Err(InvalidTransition);
        }
        self.last_ms = now_ms;
        if self.deadline_ms.is_some_and(|deadline| now_ms >= deadline) {
            match self.phase {
                Armed => self.phase = Stopped,             // no mutation permitted yet
                Starting => self.phase = RecoveryRequired, // start outcome may be unknown
                Capturing => self.phase = StopRequired,
                _ => {}
            }
        }
        if matches!(self.phase, Stopped | RecoveryRequired) {
            return if event == Tick {
                Ok(self.phase)
            } else {
                Err(InvalidTransition)
            };
        }
        self.phase = match (self.phase, event) {
            (
                Prepared,
                Arm {
                    exclusive: true,
                    idle_verified: true,
                    filters_empty: true,
                    component_verified: true,
                    watchdog_armed: true,
                },
            ) => {
                self.deadline_ms = Some(
                    now_ms
                        .checked_add(self.duration_ms)
                        .ok_or(InvalidTransition)?,
                );
                Armed
            }
            (Armed, Begin) => Starting,
            (Starting, StartVerified) => Capturing,
            (Prepared | Armed, StopRequested | UiLost) => Stopped,
            (Starting, StopRequested | UiLost | Uncertain) => RecoveryRequired,
            (Capturing, StopRequested | UiLost) => StopRequired,
            (
                StopRequired,
                BeginStop {
                    ownership_verified: true,
                },
            ) => Stopping,
            (
                StopRequired,
                BeginStop {
                    ownership_verified: false,
                },
            ) => RecoveryRequired,
            (
                Stopping,
                StopVerified {
                    idle_verified: true,
                    owned_filter_removed: true,
                },
            ) => Stopped,
            (Stopping, StopVerified { .. }) => RecoveryRequired,
            (Capturing | StopRequired | Stopping, Uncertain) => RecoveryRequired,
            (_, Tick) => self.phase,
            _ => return Err(InvalidTransition),
        };
        Ok(self.phase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Request {
        Request {
            component_id: 4,
            target: "192.0.2.10".parse().unwrap(),
            protocol: Protocol::Tcp,
            port: Some(9507),
            duration_seconds: 30,
            file_size_mb: 16,
            packet_bytes: 256,
            authorized: true,
        }
    }
    fn arm() -> Event {
        Event::Arm {
            exclusive: true,
            idle_verified: true,
            filters_empty: true,
            component_verified: true,
            watchdog_armed: true,
        }
    }
    #[test]
    fn preview_is_bounded_and_never_authorizes_start() {
        let plan = prepare(request()).unwrap();
        assert!(!plan.start_available);
        assert_eq!(plan.log_mode, "circular");
        assert!(plan
            .filter_arguments
            .windows(2)
            .any(|w| w[0] == "-p" && w[1] == "9507"));
        assert!(plan.capture_arguments.contains(&"<owned-etl>".into()));
        assert!(prepare(Request {
            authorized: false,
            ..request()
        })
        .is_err());
        assert!(prepare(Request {
            component_id: 0,
            ..request()
        })
        .is_err());
        assert!(prepare(Request {
            port: Some(0),
            ..request()
        })
        .is_err());
        assert!(prepare(Request {
            protocol: Protocol::Icmp,
            ..request()
        })
        .is_err());
        assert!(prepare(Request {
            duration_seconds: 121,
            ..request()
        })
        .is_err());
        assert!(prepare(Request {
            file_size_mb: 65,
            ..request()
        })
        .is_err());
        assert!(prepare(Request {
            packet_bytes: 0,
            ..request()
        })
        .is_err());
        assert!(prepare(Request {
            target: "224.0.0.1".parse().unwrap(),
            ..request()
        })
        .is_err());
    }
    #[test]
    fn ownership_and_watchdog_gate_mutation() {
        let mut life = Lifecycle::new(30, 0).unwrap();
        assert!(life.advance(0, Event::Begin).is_err());
        assert!(life
            .advance(
                0,
                Event::Arm {
                    exclusive: true,
                    idle_verified: false,
                    filters_empty: true,
                    component_verified: true,
                    watchdog_armed: true
                }
            )
            .is_err());
        life.advance(0, arm()).unwrap();
        assert_eq!(life.deadline_ms(), Some(30_000));
        life.advance(1, Event::Begin).unwrap();
        life.advance(2, Event::StartVerified).unwrap();
        assert_eq!(
            life.advance(30_000, Event::Tick).unwrap(),
            Phase::StopRequired
        );
        assert_eq!(
            life.advance(
                30_001,
                Event::BeginStop {
                    ownership_verified: false
                }
            )
            .unwrap(),
            Phase::RecoveryRequired
        );
    }
    #[test]
    fn verified_stop_and_uncertain_start_are_distinct() {
        let mut life = Lifecycle::new(5, 0).unwrap();
        life.advance(0, arm()).unwrap();
        life.advance(1, Event::Begin).unwrap();
        life.advance(2, Event::StartVerified).unwrap();
        life.advance(3, Event::UiLost).unwrap();
        life.advance(
            4,
            Event::BeginStop {
                ownership_verified: true,
            },
        )
        .unwrap();
        assert_eq!(
            life.advance(
                5,
                Event::StopVerified {
                    idle_verified: true,
                    owned_filter_removed: true
                }
            )
            .unwrap(),
            Phase::Stopped
        );
        let mut life = Lifecycle::new(5, 0).unwrap();
        life.advance(0, arm()).unwrap();
        life.advance(1, Event::Begin).unwrap();
        assert_eq!(
            life.advance(5000, Event::Tick).unwrap(),
            Phase::RecoveryRequired
        );
    }
}
