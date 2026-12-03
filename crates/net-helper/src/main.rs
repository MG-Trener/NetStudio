//! Separate process prototype: no live backend wired to command line.
use netstudio_net_helper::{firewall_protocol, Cleanup, Supervisor, Trial, TrialBackend};
use std::{
    io::{self, BufRead, Read, Write},
    sync::mpsc,
    time::{Duration, Instant},
};

struct Simulation;
impl TrialBackend for Simulation {
    type Receipt = ();
    fn create(&mut self, _: &Trial) -> Result<(), &'static str> {
        Ok(())
    }
    fn rollback(&mut self, _: &()) -> Cleanup {
        Cleanup::Removed
    }
}

fn main() {
    // Fixed validation mode only; it cannot reach any OS or journal backend.
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() == 1 && args[0] == "--firewall-validate" {
        std::process::exit(validate_firewall_frame());
    }
    if args.len() != 1 || args[0] != "--simulate" {
        eprintln!("NetStudio helper prototype: --simulate or --firewall-validate only; no live network changes");
        std::process::exit(2);
    }
    let trial = Trial {
        adapter_guid: uuid::Uuid::from_u128(1),
        address: "192.168.50.10".parse().unwrap(),
        target: "192.168.50.3".parse().unwrap(),
        prefix: 24,
    };
    let start = Instant::now();
    let mut supervisor = Supervisor::begin(Simulation, &trial, 0).expect("fixed fixture");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        // Any input, EOF, or read error requests cleanup. Only one byte needed;
        // no unbounded line buffering or interpreter.
        let mut input = io::stdin().lock();
        let _ = input.fill_buf();
        let _ = tx.send(());
    });
    println!("SIMULATED_LEASE_ARMED 90");
    let _ = io::stdout().flush();
    loop {
        let now = start.elapsed().as_millis().min(u64::MAX as u128) as u64;
        if let Some(result) = supervisor.tick(now) {
            println!("SIMULATED_CLEANUP {result:?}");
            break;
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                let result = supervisor.stop();
                println!("SIMULATED_CLEANUP {result:?}");
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

// EOF-delimited one-frame validation harness. Bound input, time and output;
// no command execution, no approval, no durable state, no privilege request.
fn validate_firewall_frame() -> i32 {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut input = Vec::new();
        let read = io::stdin()
            .lock()
            .take((firewall_protocol::MAX_FRAME + 1) as u64)
            .read_to_end(&mut input);
        let _ = tx.send(read.ok().map(|_| input));
    });
    let result = rx.recv_timeout(Duration::from_secs(5));
    let reply = match result {
        Ok(Some(bytes)) => firewall_protocol::validate_frame(&bytes),
        _ => firewall_protocol::ValidationReply::refused(),
    };
    let success = reply.valid;
    if let Ok(json) = serde_json::to_string(&reply) {
        println!("{json}");
    } else {
        return 2;
    }
    if success {
        0
    } else {
        2
    }
}
