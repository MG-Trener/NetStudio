use netstudio_core::ScanMode;
use serde::{Deserialize, Serialize};
use std::{
    io::ErrorKind,
    net::SocketAddr,
    time::{Duration, Instant},
};
use tokio::{net::TcpStream, task::JoinSet};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProbeState {
    Open,
    Refused,
    Timeout,
    Unreachable,
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Probe {
    pub endpoint: String,
    pub state: ProbeState,
    pub elapsed_ms: u64,
}

fn classify_connect_error(kind: ErrorKind) -> ProbeState {
    match kind {
        ErrorKind::ConnectionRefused => ProbeState::Refused,
        ErrorKind::TimedOut => ProbeState::Timeout,
        ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => ProbeState::Unreachable,
        _ => ProbeState::Unknown,
    }
}

async fn probe(
    endpoint: SocketAddr,
    timeout: Duration,
    cancel: CancellationToken,
) -> Option<Probe> {
    let started = Instant::now();
    let state = tokio::select! {
        biased;
        _ = cancel.cancelled() => return None,
        result = tokio::time::timeout(timeout, TcpStream::connect(endpoint)) => match result {
            Ok(Ok(stream)) => { drop(stream); ProbeState::Open }
            Err(_) => ProbeState::Timeout,
            Ok(Err(error)) => classify_connect_error(error.kind()),
        }
    };
    Some(Probe {
        endpoint: endpoint.to_string(),
        state,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

pub struct ScanOutcome {
    pub results: Vec<Probe>,
    pub cancelled: bool,
    pub failed: bool,
}

/// Caller supplies validated endpoints; no implicit discovery or external requests.
pub async fn scan(
    endpoints: Vec<SocketAddr>,
    timeout: Duration,
    cancel: CancellationToken,
    progress: impl FnMut(&Probe) + Send,
) -> ScanOutcome {
    scan_with_mode(endpoints, timeout, ScanMode::Standard, cancel, progress).await
}

/// Fixed load presets cap both concurrent sockets and the launch rate.
/// No retry, automatic escalation, or probing outside the provided targets.
pub async fn scan_with_mode(
    endpoints: Vec<SocketAddr>,
    timeout: Duration,
    mode: ScanMode,
    cancel: CancellationToken,
    mut progress: impl FnMut(&Probe) + Send,
) -> ScanOutcome {
    if endpoints.is_empty()
        || endpoints.len() > netstudio_core::MAX_SCAN_ENDPOINTS
        || !(500..=5000).contains(&timeout.as_millis())
    {
        return ScanOutcome {
            results: Vec::new(),
            cancelled: false,
            failed: true,
        };
    }
    let mut remaining = endpoints.into_iter();
    let mut tasks = JoinSet::new();
    let mut results = Vec::new();
    let mut failed = false;
    let launch_interval = Duration::from_millis(mode.launch_interval_ms());
    let mut last_launch: Option<Instant> = None;
    loop {
        while tasks.len() < mode.parallelism() && !cancel.is_cancelled() {
            let Some(endpoint) = remaining.next() else {
                break;
            };
            if let Some(previous) = last_launch {
                let wait = launch_interval.saturating_sub(previous.elapsed());
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(wait) => {}
                }
            }
            if cancel.is_cancelled() {
                break;
            }
            tasks.spawn(probe(endpoint, timeout, cancel.clone()));
            last_launch = Some(Instant::now());
        }
        if tasks.is_empty() {
            break;
        }
        match tasks.join_next().await {
            Some(Ok(Some(result))) => {
                progress(&result);
                results.push(result);
            }
            Some(Ok(None)) => {}
            Some(Err(_)) => {
                failed = true;
                tasks.abort_all();
                while tasks.join_next().await.is_some() {}
                break;
            }
            None => break,
        }
    }
    ScanOutcome {
        results,
        cancelled: cancel.is_cancelled(),
        failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connect_error_classification_preserves_distinct_states() {
        assert_eq!(
            classify_connect_error(ErrorKind::ConnectionRefused),
            ProbeState::Refused
        );
        assert_eq!(
            classify_connect_error(ErrorKind::TimedOut),
            ProbeState::Timeout
        );
        assert_eq!(
            classify_connect_error(ErrorKind::NetworkUnreachable),
            ProbeState::Unreachable
        );
        assert_eq!(
            classify_connect_error(ErrorKind::HostUnreachable),
            ProbeState::Unreachable
        );
        assert_eq!(
            classify_connect_error(ErrorKind::PermissionDenied),
            ProbeState::Unknown
        );
    }

    #[tokio::test]
    async fn loopback_listener_open() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let result = scan(
            vec![listener.local_addr().unwrap()],
            Duration::from_secs(1),
            CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(result.results[0].state, ProbeState::Open);
        assert!(!result.failed);
    }
    #[tokio::test]
    async fn loopback_closed_port_refused() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = listener.local_addr().unwrap();
        drop(listener);
        // Windows can report connection refusal after the one-second probe deadline.
        // Use a longer supported scanner timeout for this native integration test.
        let result = scan(
            vec![endpoint],
            Duration::from_secs(3),
            CancellationToken::new(),
            |_| {},
        )
        .await;
        assert!(!result.failed);
        assert_eq!(
            result.results[0].state,
            ProbeState::Refused,
            "closed loopback port: {:?}",
            result.results[0]
        );
    }

    #[tokio::test]
    async fn cancellation_during_scan_stops_scheduling() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = listener.local_addr().unwrap();
        let token = CancellationToken::new();
        let result = scan(
            vec![endpoint; 64],
            Duration::from_secs(1),
            token.clone(),
            |_| token.cancel(),
        )
        .await;
        assert!(result.cancelled);
        assert!(!result.failed);
        assert!(!result.results.is_empty());
        assert!(result.results.len() <= 32);
    }

    #[tokio::test]
    async fn cancellation_prevents_connects() {
        let token = CancellationToken::new();
        token.cancel();
        let result = scan(
            vec!["127.0.0.1:9".parse().unwrap()],
            Duration::from_secs(1),
            token,
            |_| panic!("must not probe"),
        )
        .await;
        assert!(result.cancelled);
        assert!(result.results.is_empty());
    }
}
