//! Isolated source-bound TCP probe primitive. Not reachable from CLI or UI.
//! No scanning, SSH login, implicit retry, or fallback to OS-selected source.
//! A trusted helper must enforce authenticated, exact operation consent,
//! native DAD, source interface/route evidence and freshness before calling.
use crate::{adapt_watchdog::Evidence, Trial};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::net::TcpSocket;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeResult {
    Connected,
    Refused,
    Timeout,
    BindFailed,
    Failed,
    Cancelled,
    Invalid,
}
impl ProbeResult {
    // A refusal is not proof that the intended service is accessible.
    pub fn evidence(self) -> Evidence {
        match self {
            Self::Connected => Evidence::Pass,
            Self::Cancelled | Self::Invalid => Evidence::Unknown,
            _ => Evidence::Fail,
        }
    }
}

/// One connection to the exact private target and explicitly selected TCP
/// port, no payload. Successful bind alone does not prove outgoing interface;
/// an independent native source-route verification must also pass.
/// Closing the socket is not proof of established SSH or critical SSH health.
pub async fn probe(trial: &Trial, port: u16, cancel: &CancellationToken) -> ProbeResult {
    if trial.validate().is_err() || port == 0 {
        return ProbeResult::Invalid;
    }
    if cancel.is_cancelled() {
        return ProbeResult::Cancelled;
    }
    let Ok(socket) = TcpSocket::new_v4() else {
        return ProbeResult::Failed;
    };
    if socket
        .bind(SocketAddr::new(IpAddr::V4(trial.address), 0))
        .is_err()
    {
        return ProbeResult::BindFailed;
    }
    let target = SocketAddr::new(IpAddr::V4(trial.target), port);
    tokio::select! {
        biased;
        _=cancel.cancelled()=>ProbeResult::Cancelled,
        result=tokio::time::timeout(Duration::from_secs(2),socket.connect(target))=>{
            match result{
                Err(_)=>ProbeResult::Timeout,
                Ok(Err(e)) if e.kind()==std::io::ErrorKind::ConnectionRefused=>ProbeResult::Refused,
                Ok(Err(_))=>ProbeResult::Failed,
                Ok(Ok(stream))=>{
                    if stream.local_addr().ok().is_some_and(|a|a.ip()==IpAddr::V4(trial.address))
                        &&stream.peer_addr().ok()==Some(target){ProbeResult::Connected}else{ProbeResult::Failed}
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_connected_is_positive_evidence() {
        assert_eq!(ProbeResult::Connected.evidence(), Evidence::Pass);
        for r in [
            ProbeResult::Refused,
            ProbeResult::Timeout,
            ProbeResult::BindFailed,
            ProbeResult::Failed,
        ] {
            assert_eq!(r.evidence(), Evidence::Fail);
        }
        assert_eq!(ProbeResult::Cancelled.evidence(), Evidence::Unknown);
    }
}
