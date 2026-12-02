//! Separate process prototype: no live backend wired to command line.
use netstudio_net_helper::{Cleanup, Supervisor, Trial, TrialBackend};
use std::{
    io::{self, BufRead, Write},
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
    // Exact fixed option; never deserialize a user-supplied mutation request.
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--simulate"] {
        eprintln!("NetStudio helper prototype: --simulate only; no live network changes");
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
