pub mod adapt;
pub mod diagnostics;
pub mod dns;
pub mod firewall;
pub mod ping;
pub mod pktmon;
pub mod npcap;
pub mod trace;

mod process;

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub os: &'static str,
    pub arch: &'static str,
    pub tcp_connect: bool,
    pub capture: &'static str,
    pub privileged_changes: &'static str,
}
pub fn capabilities() -> Capabilities {
    Capabilities {
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        tcp_connect: cfg!(any(target_os = "windows", target_os = "linux")),
        capture: "planned",
        privileged_changes: "planned",
    }
}
