//! One-shot LAN TCP benchmark. No automatic discovery, public service or network mutation.
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::State;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpSocket, TcpStream},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const MIB: u64 = 1024 * 1024;
const MAGIC: &[u8; 4] = b"NST1";
const MAX_SAMPLES: usize = 320;
fn default_rate() -> u32 {
    100
}
fn valid_rate(rate: u32) -> bool {
    matches!(rate, 0 | 50 | 100 | 250 | 500)
}
fn chunk_delay(bytes: usize, rate: u32) -> Duration {
    if rate == 0 {
        return Duration::ZERO;
    }
    Duration::from_nanos((bytes as u64 * 8000).div_ceil(u64::from(rate)))
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    elapsed_micros: u64,
    bytes: u64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Upload,
    Download,
}
#[derive(Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Server {
        bind: Ipv4Addr,
        peer: Ipv4Addr,
        port: u16,
        #[serde(default = "default_rate", rename = "rateMbps")]
        rate_mbps: u32,
        authorized: bool,
    },
    Client {
        target: Ipv4Addr,
        source: Option<Ipv4Addr>,
        port: u16,
        code: String,
        direction: Direction,
        #[serde(rename = "sizeMiB")]
        size_mib: u64,
        #[serde(default = "default_rate", rename = "rateMbps")]
        rate_mbps: u32,
        authorized: bool,
    },
}
fn lan(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private()
}
fn valid_bytes(bytes: u64) -> bool {
    bytes.is_multiple_of(MIB) && matches!(bytes / MIB, 8 | 32 | 128)
}
fn err(code: &'static str, message: &'static str) -> ErrorDto {
    ErrorDto {
        code,
        message,
        retryable: true,
    }
}
fn io_error(_: std::io::Error) -> ErrorDto {
    err("connect", "Speed test socket I/O failed")
}
fn unavailable() -> ErrorDto {
    err("internal", "Speed test state unavailable")
}
fn validate(request: &Request) -> Result<(), ErrorDto> {
    let valid = match request {
        Request::Server {
            bind,
            peer,
            port,
            rate_mbps,
            authorized,
        } => {
            valid_rate(*rate_mbps)
                && *authorized
                && lan(*bind)
                && lan(*peer)
                && bind.is_loopback() == peer.is_loopback()
                && *port >= 1024
        }
        Request::Client {
            target,
            source,
            port,
            code,
            size_mib,
            rate_mbps,
            authorized,
            ..
        } => {
            valid_rate(*rate_mbps)
                && *authorized
                && lan(*target)
                && source.is_none_or(|ip| lan(ip) && ip.is_loopback() == target.is_loopback())
                && *port >= 1024
                && Uuid::parse_str(code).is_ok()
                && matches!(*size_mib, 8 | 32 | 128)
        }
    };
    if valid {
        Ok(())
    } else {
        Err(ErrorDto::validation(
            "Authorized private or loopback IPv4, valid port and test limits required",
        ))
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    id: String,
    state: &'static str,
    phase: &'static str,
    role: &'static str,
    endpoint: String,
    code: Option<String>,
    direction: Option<Direction>,
    bytes: u64,
    total: Option<u64>,
    receiver_micros: Option<u64>,
    handshake_ms: Option<u64>,
    message: Option<&'static str>,
    rate_mbps: u32,
    sending: Option<bool>,
    samples: Vec<Sample>,
}
struct Job {
    snapshot: Snapshot,
    cancel: CancellationToken,
}
#[derive(Clone, Default)]
pub struct SpeedState {
    current: Arc<Mutex<Option<Job>>>,
    shutdown: CancellationToken,
}
impl SpeedState {
    fn update(&self, id: &str, f: impl FnOnce(&mut Snapshot)) {
        if let Ok(mut g) = self.current.lock() {
            if let Some(j) = g.as_mut().filter(|j| j.snapshot.id == id) {
                f(&mut j.snapshot);
            }
        }
    }
    pub fn stop_on_exit(&self) {
        self.shutdown.cancel();
    }
}
fn header(code: Uuid, direction: Direction, bytes: u64) -> [u8; 29] {
    let mut h = [0; 29];
    h[..4].copy_from_slice(MAGIC);
    h[4..20].copy_from_slice(code.as_bytes());
    h[20] = if direction == Direction::Upload { 0 } else { 1 };
    h[21..].copy_from_slice(&bytes.to_be_bytes());
    h
}
fn parse_header(h: &[u8; 29], code: Uuid) -> Result<(Direction, u64), ErrorDto> {
    if &h[..4] != MAGIC || &h[4..20] != code.as_bytes() {
        return Err(ErrorDto::validation(
            "Speed test peer or session code mismatch",
        ));
    }
    let direction = match h[20] {
        0 => Direction::Upload,
        1 => Direction::Download,
        _ => return Err(ErrorDto::validation("Invalid speed test direction")),
    };
    let bytes = u64::from_be_bytes(h[21..].try_into().map_err(|_| unavailable())?);
    if !valid_bytes(bytes) {
        return Err(ErrorDto::validation("Invalid speed test volume"));
    }
    Ok((direction, bytes))
}
// Receiver measures its exact payload read interval. A sender uses the
// explicitly trusted peer's completion receipt, not local write buffering.
async fn exchange(
    stream: &mut TcpStream,
    send: bool,
    bytes: u64,
    rate: u32,
    mut progress: impl FnMut(u64, u64),
) -> Result<u64, ErrorDto> {
    let mut buffer = vec![0u8; 64 * 1024];
    let start = Instant::now();
    let mut last = start;
    let mut done = 0;
    progress(0, 0);
    while done < bytes {
        let n = (bytes - done).min(buffer.len() as u64) as usize;
        if send {
            // Conservative pacing: never catch up in bursts after a slow write.
            let delay = chunk_delay(n, rate);
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            stream.write_all(&buffer[..n]).await.map_err(io_error)?;
        } else {
            stream
                .read_exact(&mut buffer[..n])
                .await
                .map_err(io_error)?;
        }
        done += n as u64;
        if done == bytes || last.elapsed() >= Duration::from_millis(200) {
            progress(done, start.elapsed().as_micros().max(1) as u64);
            last = Instant::now();
        }
    }
    if send {
        let mut receipt = [0; 16];
        stream.read_exact(&mut receipt).await.map_err(io_error)?;
        let count = u64::from_be_bytes(receipt[..8].try_into().map_err(|_| unavailable())?);
        let micros = u64::from_be_bytes(receipt[8..].try_into().map_err(|_| unavailable())?);
        if count != bytes || !(1..=60_000_000).contains(&micros) {
            return Err(ErrorDto::validation("Invalid speed test receipt"));
        }
        Ok(micros)
    } else {
        let micros = start.elapsed().as_micros().max(1) as u64;
        let mut receipt = [0; 16];
        receipt[..8].copy_from_slice(&done.to_be_bytes());
        receipt[8..].copy_from_slice(&micros.to_be_bytes());
        stream.write_all(&receipt).await.map_err(io_error)?;
        Ok(micros)
    }
}
async fn execute(
    request: Request,
    session: Option<Uuid>,
    state: &SpeedState,
    id: &str,
) -> Result<u64, ErrorDto> {
    let (mut stream, direction, bytes, send, rate) = match request {
        Request::Server {
            bind,
            peer,
            port,
            rate_mbps,
            ..
        } => {
            let code = session.ok_or_else(unavailable)?;
            let listener = TcpListener::bind(SocketAddr::from((bind, port)))
                .await
                .map_err(io_error)?;
            state.update(id, |s| {
                s.phase = "waiting";
                s.code = Some(code.to_string());
            });
            let (mut stream, remote) = listener.accept().await.map_err(io_error)?;
            drop(listener);
            if remote.ip() != IpAddr::V4(peer) {
                return Err(ErrorDto::validation("Unexpected speed test peer"));
            }
            let mut h = [0; 29];
            stream.read_exact(&mut h).await.map_err(io_error)?;
            let (direction, bytes) = parse_header(&h, code)?;
            stream.write_all(b"OK").await.map_err(io_error)?;
            (
                stream,
                direction,
                bytes,
                direction == Direction::Download,
                rate_mbps,
            )
        }
        Request::Client {
            target,
            source,
            port,
            code,
            direction,
            size_mib,
            rate_mbps,
            ..
        } => {
            let code =
                Uuid::parse_str(&code).map_err(|_| ErrorDto::validation("Invalid session code"))?;
            let socket = TcpSocket::new_v4().map_err(io_error)?;
            if let Some(source) = source {
                socket
                    .bind(SocketAddr::from((source, 0)))
                    .map_err(io_error)?;
            }
            let start = Instant::now();
            let mut stream = socket
                .connect(SocketAddr::from((target, port)))
                .await
                .map_err(io_error)?;
            let bytes = size_mib * MIB;
            stream
                .write_all(&header(code, direction, bytes))
                .await
                .map_err(io_error)?;
            let mut ack = [0; 2];
            stream.read_exact(&mut ack).await.map_err(io_error)?;
            if &ack != b"OK" {
                return Err(ErrorDto::validation("Speed test handshake failed"));
            }
            state.update(id, |s| {
                s.handshake_ms = Some(start.elapsed().as_millis() as u64)
            });
            (
                stream,
                direction,
                bytes,
                direction == Direction::Upload,
                rate_mbps,
            )
        }
    };
    state.update(id, |s| {
        s.phase = "transfer";
        s.code = None;
        s.direction = Some(direction);
        s.total = Some(bytes);
        s.sending = Some(send);
    });
    exchange(&mut stream, send, bytes, rate, |n, micros| {
        state.update(id, |s| {
            s.bytes = n;
            if s.samples.len() == MAX_SAMPLES {
                s.samples.remove(0);
            }
            s.samples.push(Sample {
                elapsed_micros: micros,
                bytes: n,
            });
        })
    })
    .await
}
#[tauri::command]
pub fn speed_get(state: State<'_, SpeedState>) -> Result<Option<Snapshot>, ErrorDto> {
    Ok(state
        .current
        .lock()
        .map_err(|_| unavailable())?
        .as_ref()
        .map(|j| j.snapshot.clone()))
}
#[tauri::command]
pub fn speed_cancel(id: String, state: State<'_, SpeedState>) -> Result<(), ErrorDto> {
    let mut g = state.current.lock().map_err(|_| unavailable())?;
    let j = g
        .as_mut()
        .filter(|j| j.snapshot.id == id)
        .ok_or_else(|| ErrorDto::validation("Unknown speed test"))?;
    if j.snapshot.state == "running" {
        j.snapshot.state = "cancelling";
        j.cancel.cancel();
    }
    Ok(())
}
#[tauri::command]
pub fn speed_start(request: Request, state: State<'_, SpeedState>) -> Result<String, ErrorDto> {
    validate(&request)?;
    let state = state.inner().clone();
    let token = state.shutdown.child_token();
    if token.is_cancelled() {
        return Err(err("cancelled", "Application is closing"));
    }
    let id = Uuid::new_v4().to_string();
    let (role, endpoint, session, direction, total, seconds, rate_mbps) = match &request {
        Request::Server {
            bind,
            port,
            rate_mbps,
            ..
        } => (
            "server",
            format!("{bind}:{port}"),
            Some(Uuid::new_v4()),
            None,
            None,
            60,
            *rate_mbps,
        ),
        Request::Client {
            target,
            port,
            direction,
            size_mib,
            rate_mbps,
            ..
        } => (
            "client",
            format!("{target}:{port}"),
            None,
            Some(*direction),
            Some(*size_mib * MIB),
            30,
            *rate_mbps,
        ),
    };
    {
        let mut g = state.current.lock().map_err(|_| unavailable())?;
        if g.as_ref()
            .is_some_and(|j| matches!(j.snapshot.state, "running" | "cancelling"))
        {
            return Err(err("busy", "A speed test is already active"));
        }
        *g = Some(Job {
            snapshot: Snapshot {
                id: id.clone(),
                state: "running",
                phase: "starting",
                role,
                endpoint,
                code: None,
                direction,
                bytes: 0,
                total,
                receiver_micros: None,
                handshake_ms: None,
                message: None,
                rate_mbps,
                sending: None,
                samples: Vec::new(),
            },
            cancel: token.clone(),
        });
    }
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let result = tokio::select! {
            biased;
            _=token.cancelled()=>Err(err("cancelled","Speed test cancelled")),
            r=tokio::time::timeout(Duration::from_secs(seconds),execute(request,session,&state,&task_id))=>r.unwrap_or_else(|_|Err(err("timeout","Speed test timed out"))),
        };
        state.update(&task_id, |s| {
            s.phase = "finished";
            s.code = None;
            match result {
                Ok(micros) => {
                    s.state = "completed";
                    s.receiver_micros = Some(micros);
                }
                Err(e) => {
                    s.state = if e.code == "cancelled" {
                        "cancelled"
                    } else {
                        "failed"
                    };
                    s.message = Some(e.message);
                }
            }
        });
    });
    Ok(id)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pacing_is_bounded() {
        assert_eq!(chunk_delay(65536, 100), Duration::from_nanos(5_242_880));
        assert_eq!(chunk_delay(65536, 50), Duration::from_nanos(10_485_760));
        assert_eq!(chunk_delay(65536, 0), Duration::ZERO);
        assert!(!valid_rate(1));
        assert!(!valid_rate(1000));
    }
    #[test]
    fn debian_peer_wire_fixture() {
        let code = Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap();
        let expected: [u8; 29] = [
            0x4e, 0x53, 0x54, 0x31, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99,
            0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x00,
            0x00,
        ];
        assert_eq!(header(code, Direction::Download, 8 * MIB), expected);
        assert_eq!(
            parse_header(&expected, code).unwrap(),
            (Direction::Download, 8 * MIB)
        );
    }
    #[test]
    fn scope_and_wire_limits() {
        let code = Uuid::new_v4();
        let h = header(code, Direction::Upload, 8 * MIB);
        assert_eq!(
            parse_header(&h, code).unwrap(),
            (Direction::Upload, 8 * MIB)
        );
        assert!(parse_header(&h, Uuid::new_v4()).is_err());
        assert!(parse_header(&header(code, Direction::Download, 129 * MIB), code).is_err());
        for ip in ["0.0.0.0", "8.8.8.8", "224.0.0.1", "255.255.255.255"] {
            assert!(!lan(ip.parse().unwrap()));
        }
        assert!(lan(Ipv4Addr::LOCALHOST));
        assert!(lan("192.168.50.1".parse().unwrap()));
    }
    #[tokio::test]
    async fn both_directions_loopback() {
        for send in [true, false] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                exchange(&mut stream, !send, 8 * MIB, 0, |_, _| {})
                    .await
                    .unwrap()
            });
            tokio::time::timeout(Duration::from_secs(10), async {
                let mut stream = TcpStream::connect(addr).await.unwrap();
                let mut progress = 0;
                let micros = exchange(&mut stream, send, 8 * MIB, 0, |n, _| progress = n)
                    .await
                    .unwrap();
                assert_eq!(progress, 8 * MIB);
                assert_eq!(micros, server.await.unwrap());
                assert!(micros > 0);
            })
            .await
            .unwrap();
        }
    }
}
