use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[test]
fn standalone_simulation_cleans_up_on_closed_input() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_netstudio-net-helper"))
        .arg("--simulate")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn simulation");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if child.try_wait().expect("poll child").is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("simulation did not exit after EOF");
        }
        thread::sleep(Duration::from_millis(25));
    }
    let output = child.wait_with_output().expect("collect output");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("SIMULATED_LEASE_ARMED 90"));
    assert!(text.contains("SIMULATED_CLEANUP Removed"));
}

#[test]
fn executable_rejects_live_apply_argument() {
    let output = Command::new(env!("CARGO_BIN_EXE_netstudio-net-helper"))
        .arg("--apply")
        .stdin(Stdio::null())
        .output()
        .expect("run refusal");
    assert_eq!(output.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("LEASE_ARMED"));
}

#[test]
fn firewall_validation_process_never_applies() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_netstudio-net-helper"))
        .arg("--firewall-validate")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let frame=br#"{"version":1,"requestId":"00112233-4455-6677-8899-aabbccddeeff","request":{"operation":"delete","id":"00112233-4455-6677-8899-aabbccddeeff"}}"#;
    child.stdin.take().unwrap().write_all(frame).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["valid"], true);
    assert_eq!(reply["applied"], false);
    assert_eq!(reply["code"], "validation_only");
}

#[test]
fn firewall_validation_rejects_arbitrary_operations() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_netstudio-net-helper"))
        .arg("--firewall-validate")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(br#"{"version":1,"requestId":"00112233-4455-6677-8899-aabbccddeeff","request":{"operation":"run","command":"anything"}}"#).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["valid"], false);
    assert_eq!(reply["applied"], false);
}
