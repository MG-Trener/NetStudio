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
