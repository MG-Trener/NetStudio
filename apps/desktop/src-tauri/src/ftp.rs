//! Explicit, bounded FTP/FTPS client. No active mode or arbitrary commands.
#[path = "ftp_mutation.rs"]
mod mutation;
#[path = "ftp_tls.rs"]
mod tls;
#[path = "ftp_transfer.rs"]
mod transfer;
use base64::{engine::general_purpose::STANDARD, Engine};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::Duration,
};
use tauri::State;
pub use tls::{canonical_host, Mode};
use tls::{Security, Wire};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

const FILE_LIMIT: usize = 8 * 1024 * 1024;
const LIST_LIMIT: usize = 256 * 1024;
const REPLY_LIMIT: usize = 16 * 1024;
const ENTRY_LIMIT: usize = 1000;

fn fail(message: &'static str) -> ErrorDto {
    ErrorDto {
        code: "ftp_failed",
        message,
        retryable: true,
    }
}
fn safe(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}
fn remote_path(value: &str) -> Result<(), ErrorDto> {
    if !safe(value, 2048) || value.starts_with('-') {
        return Err(ErrorDto::validation("Invalid FTP path"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Connect {
        host: String,
        port: u16,
        username: String,
        password: String,
        authorized: bool,
        cleartext: bool,
        #[serde(default)]
        mode: Mode,
        #[serde(default, rename = "initialRemote")]
        initial_remote: Option<String>,
    },
    List {},
    Mutate {
        #[serde(rename = "expectedDirectory")]
        expected_directory: String,
        mutation: mutation::Mutation,
    },
    Cwd {
        path: String,
    },
    Download {
        path: String,
        destination: String,
        #[serde(rename = "expectedDirectory")]
        expected_directory: String,
        #[serde(rename = "transferId")]
        transfer_id: String,
    },
    Upload {
        data: String,
    },
    UploadLocal {
        source: String,
        #[serde(rename = "expectedSize")]
        expected_size: u64,
        #[serde(rename = "expectedModified")]
        expected_modified: u64,
        #[serde(rename = "expectedDirectory")]
        expected_directory: String,
        #[serde(rename = "transferId")]
        transfer_id: String,
    },
    Disconnect {},
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    name: String,
    kind: &'static str,
    size: Option<u64>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    state: &'static str,
    connected: bool,
    directory: Option<String>,
    entries: Vec<Entry>,
    raw_listing: Option<String>,
    limited: bool,
    transferred: Option<usize>,
    unique_name: Option<String>,
}
impl Reply {
    fn new(state: &'static str, connected: bool) -> Self {
        Self {
            state,
            connected,
            directory: None,
            entries: Vec::new(),
            raw_listing: None,
            limited: false,
            transferred: None,
            unique_name: None,
        }
    }
}

struct Control {
    io: BufReader<Wire>,
    peer: IpAddr,
    security: Option<Security>,
}
struct Response {
    code: u16,
    text: String,
}

fn reply_code(line: &[u8]) -> Option<(u16, u8)> {
    if line.len() < 4
        || !line[..3].iter().all(u8::is_ascii_digit)
        || !matches!(line[3], b' ' | b'-')
    {
        return None;
    }
    let n = (line[0] - b'0') as u16 * 100 + (line[1] - b'0') as u16 * 10 + (line[2] - b'0') as u16;
    (100..=599).contains(&n).then_some((n, line[3]))
}

impl Control {
    async fn line(&mut self, budget: &mut usize) -> Result<Vec<u8>, ErrorDto> {
        let mut out = Vec::new();
        loop {
            let available = self
                .io
                .fill_buf()
                .await
                .map_err(|_| fail("FTP control read failed"))?;
            if available.is_empty() {
                return Err(fail("FTP control connection closed"));
            }
            let n = available
                .iter()
                .position(|&b| b == b'\n')
                .map_or(available.len(), |p| p + 1);
            if n > *budget {
                return Err(fail("FTP reply exceeds limit"));
            }
            out.extend_from_slice(&available[..n]);
            *budget -= n;
            self.io.consume(n);
            if out.last() == Some(&b'\n') {
                if !out.ends_with(b"\r\n") {
                    return Err(fail("Malformed FTP line ending"));
                }
                out.truncate(out.len() - 2);
                return Ok(out);
            }
        }
    }
    async fn response(&mut self) -> Result<Response, ErrorDto> {
        let mut budget = REPLY_LIMIT;
        let first = self.line(&mut budget).await?;
        let (code, marker) = reply_code(&first).ok_or_else(|| fail("Malformed FTP reply"))?;
        let last = if marker == b'-' {
            loop {
                let line = self.line(&mut budget).await?;
                if reply_code(&line) == Some((code, b' ')) {
                    break line;
                }
            }
        } else {
            first
        };
        // Never expose raw control messages (server may echo credentials).
        Ok(Response {
            code,
            text: String::from_utf8_lossy(&last[4..]).into_owned(),
        })
    }
    async fn command(
        &mut self,
        command: &str,
        argument: Option<&str>,
    ) -> Result<Response, ErrorDto> {
        let mut line = Zeroizing::new(command.to_owned());
        if let Some(value) = argument {
            if !(safe(value, 2048) || command == "PASS" && value.is_empty()) {
                return Err(ErrorDto::validation("Invalid FTP argument"));
            }
            line.push(' ');
            line.push_str(value);
        }
        line.push_str("\r\n");
        self.io
            .get_mut()
            .write_all(line.as_bytes())
            .await
            .map_err(|_| fail("FTP command write failed"))?;
        self.io
            .get_mut()
            .flush()
            .await
            .map_err(|_| fail("FTP command flush failed"))?;
        self.response().await
    }
    async fn require(
        &mut self,
        cmd: &str,
        arg: Option<&str>,
        codes: &[u16],
    ) -> Result<Response, ErrorDto> {
        let response = self.command(cmd, arg).await?;
        if codes.contains(&response.code) {
            Ok(response)
        } else {
            Err(fail("FTP server refused the operation"))
        }
    }
    async fn passive(&mut self) -> Result<TcpStream, ErrorDto> {
        let r = self.command("EPSV", None).await?;
        let port = if r.code == 229 {
            epsv(&r.text)
        } else if self.peer.is_ipv4() && matches!(r.code, 500 | 501 | 502 | 504 | 522) {
            let r = self.require("PASV", None, &[227]).await?;
            pasv(&r.text)
        } else {
            None
        }
        .filter(|&p| p >= 1024)
        .ok_or_else(|| fail("Unsupported or unsafe FTP passive response"))?;
        // Ignore the server-provided PASV host: only the authorized control peer.
        TcpStream::connect(SocketAddr::new(self.peer, port))
            .await
            .map_err(|_| fail("FTP data connection failed"))
    }
    async fn protect_data(&self, socket: TcpStream) -> Result<Wire, ErrorDto> {
        match self.security.as_ref() {
            Some(security) => security.data(socket).await,
            None => Ok(Wire::Plain(socket)),
        }
    }
    async fn receive(
        &mut self,
        cmd: &str,
        arg: Option<&str>,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, ErrorDto> {
        let data = self.passive().await?;
        let r = self.command(cmd, arg).await?;
        if cmd == "MLSD" && matches!(r.code, 500 | 501 | 502 | 504) {
            return Ok(None);
        }
        if !matches!(r.code, 125 | 150) {
            return Err(fail("FTP data transfer refused"));
        }
        let mut out = Vec::new();
        let data = self.protect_data(data).await?;
        data.take(limit as u64 + 1)
            .read_to_end(&mut out)
            .await
            .map_err(|_| fail("FTP data read failed"))?;
        if out.len() > limit {
            return Err(ErrorDto {
                code: "output_limit",
                message: "FTP transfer exceeds size limit",
                retryable: false,
            });
        }
        if !matches!(self.response().await?.code, 226 | 250) {
            return Err(fail("FTP transfer completion not confirmed"));
        }
        Ok(Some(out))
    }
    async fn upload_unique(&mut self, bytes: &[u8]) -> Result<Reply, ErrorDto> {
        if bytes.len() > FILE_LIMIT {
            return Err(ErrorDto::validation("FTP upload exceeds 8 MiB"));
        }
        let socket = self.passive().await?;
        // STOU only: no STOR fallback or overwrite.
        let r = self.require("STOU", None, &[125, 150]).await?;
        let name = r
            .text
            .strip_prefix("FILE: ")
            .filter(|v| safe(v, 2048))
            .map(str::to_owned);
        let mut socket = self.protect_data(socket).await?;
        socket
            .write_all(bytes)
            .await
            .map_err(|_| fail("FTP upload interrupted; server may retain a partial file"))?;
        socket
            .shutdown()
            .await
            .map_err(|_| fail("FTP upload completion uncertain"))?;
        drop(socket);
        if !matches!(self.response().await?.code, 226 | 250) {
            return Err(fail("FTP upload completion uncertain"));
        }
        let mut reply = Reply::new("completed", true);
        reply.transferred = Some(bytes.len());
        reply.unique_name = name;
        Ok(reply)
    }
    async fn listing(&mut self) -> Result<Reply, ErrorDto> {
        let mut reply = Reply::new("completed", true);
        let pwd = self.require("PWD", None, &[257]).await?;
        reply.directory = quoted_path(&pwd.text);
        if let Some(bytes) = self.receive("MLSD", None, LIST_LIMIT).await? {
            let (entries, limited) = mlsd(&bytes)?;
            reply.entries = entries;
            reply.limited = limited;
        } else {
            let bytes = self
                .receive("LIST", None, LIST_LIMIT)
                .await?
                .ok_or_else(|| fail("FTP listing unavailable"))?;
            // LIST format is server-specific. Never guess file type/path from it.
            reply.raw_listing = Some(
                String::from_utf8_lossy(&bytes)
                    .chars()
                    .filter(|c| !c.is_control() || matches!(c, '\r' | '\n' | '\t'))
                    .collect(),
            );
        }
        Ok(reply)
    }
}

fn parentheses(text: &str) -> Option<&str> {
    let (_, tail) = text.split_once('(')?;
    let (value, _) = tail.split_once(')')?;
    Some(value)
}
fn epsv(text: &str) -> Option<u16> {
    let b = parentheses(text)?.as_bytes();
    if b.len() < 5 || b[0] != b[1] || b[0] != b[2] || b[0] != *b.last()? || b[0].is_ascii_digit() {
        return None;
    }
    std::str::from_utf8(&b[3..b.len() - 1]).ok()?.parse().ok()
}
fn pasv(text: &str) -> Option<u16> {
    let numbers: Vec<u8> = parentheses(text)?
        .split(',')
        .map(|v| v.trim().parse::<u8>())
        .collect::<Result<_, _>>()
        .ok()?;
    if numbers.len() != 6 {
        return None;
    }
    Some(u16::from(numbers[4]) * 256 + u16::from(numbers[5]))
}
fn quoted_path(text: &str) -> Option<String> {
    let mut chars = text.strip_prefix('"')?.chars().peekable();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if chars.peek() == Some(&'"') {
                chars.next();
                result.push('"');
            } else {
                return safe(&result, 2048).then_some(result);
            }
        } else {
            result.push(ch);
        }
    }
    None
}
fn mlsd(bytes: &[u8]) -> Result<(Vec<Entry>, bool), ErrorDto> {
    let text = std::str::from_utf8(bytes).map_err(|_| fail("FTP listing is not UTF-8"))?;
    let mut rows = Vec::new();
    let mut limited = false;
    for line in text.lines().filter(|s| !s.is_empty()) {
        if rows.len() == ENTRY_LIMIT {
            limited = true;
            break;
        }
        let Some((facts, name)) = line.split_once(' ') else {
            limited = true;
            continue;
        };
        let mut kind = "other";
        let mut type_seen = false;
        let mut size = None;
        for fact in facts.split(';') {
            if let Some((k, v)) = fact.split_once('=') {
                if k.eq_ignore_ascii_case("type") {
                    if type_seen {
                        limited = true;
                    }
                    type_seen = true;
                    kind = match v.to_ascii_lowercase().as_str() {
                        "file" => "file",
                        "dir" => "directory",
                        "cdir" | "pdir" => "skip",
                        _ => "other",
                    };
                } else if k.eq_ignore_ascii_case("size") {
                    size = v
                        .parse::<u64>()
                        .ok()
                        .filter(|&v| v <= 9_007_199_254_740_991);
                }
            }
        }
        if kind == "skip" {
            continue;
        }
        if !type_seen
            || !safe(name, 2048)
            || name.starts_with('-')
            || name.contains('/')
            || name.contains('\\')
            || matches!(name, "." | "..")
        {
            limited = true;
            continue;
        }
        rows.push(Entry {
            name: name.to_owned(),
            kind,
            size,
        });
    }
    Ok((rows, limited))
}

async fn login(
    host: String,
    port: u16,
    username: String,
    password: Zeroizing<String>,
    authorized: bool,
    cleartext: bool,
    mode: Mode,
) -> Result<Control, ErrorDto> {
    if !authorized
        || (mode == Mode::Plain && !cleartext)
        || port == 0
        || !safe(&username, 256)
        || password.len() > 1024
        || password.chars().any(char::is_control)
    {
        return Err(ErrorDto::validation("Explicit authorized host, port, credentials and plain FTP consent required when applicable"));
    }
    let host = canonical_host(&host)?;
    let address = tls::resolve(&host, port).await?;
    let socket = TcpStream::connect(address)
        .await
        .map_err(|_| fail("FTP connection failed"))?;
    let mut security = if mode == Mode::Plain {
        None
    } else {
        Some(Security::new(&host)?)
    };
    let wire = if mode == Mode::Implicit {
        security
            .as_mut()
            .ok_or_else(|| fail("TLS configuration missing"))?
            .control(socket)
            .await?
    } else {
        Wire::Plain(socket)
    };
    let mut control = Control {
        io: BufReader::new(wire),
        peer: address.ip(),
        security: None,
    };
    let greeting = control.response().await?;
    if greeting.code == 120 {
        if control.response().await?.code != 220 {
            return Err(fail("FTP greeting refused"));
        }
    } else if greeting.code != 220 {
        return Err(fail("FTP greeting refused"));
    }
    if mode == Mode::Explicit {
        control.require("AUTH", Some("TLS"), &[234]).await?;
        if !control.io.buffer().is_empty() {
            return Err(fail("Unexpected plaintext after AUTH TLS"));
        }
        let Wire::Plain(socket) = control.io.into_inner() else {
            return Err(fail("Unexpected TLS transport"));
        };
        let wire = security
            .as_mut()
            .ok_or_else(|| fail("TLS configuration missing"))?
            .control(socket)
            .await?;
        control.io = BufReader::new(wire);
    }
    control.security = security;
    let user = control.command("USER", Some(&username)).await?;
    if user.code == 331 {
        control
            .require("PASS", Some(password.as_str()), &[230])
            .await?;
    } else if user.code != 230 {
        return Err(fail("FTP authentication refused"));
    }
    drop(password);
    if mode == Mode::Explicit {
        control.require("PBSZ", Some("0"), &[200]).await?;
        control.require("PROT", Some("P"), &[200]).await?;
    }
    // Implicit FTPS requires protected data from the outset, no downgrade.
    control.require("TYPE", Some("I"), &[200]).await?;
    Ok(control)
}

#[derive(Default)]
pub struct FtpState {
    session: tokio::sync::Mutex<Option<Control>>,
    active: Mutex<Option<ActiveOperation>>,
    progress: transfer::Progress,
    shutdown: CancellationToken,
}
impl FtpState {
    pub fn stop_on_exit(&self) {
        // Cancel the current request (including saved-profile lookup) and
        // refuse future requests. An idle socket can be dropped immediately.
        self.shutdown.cancel();
        if let Ok(mut session) = self.session.try_lock() {
            drop(session.take());
        }
    }
}
struct ActiveOperation {
    id: uuid::Uuid,
    token: CancellationToken,
}
fn operation_id(id: &str) -> Result<uuid::Uuid, ErrorDto> {
    uuid::Uuid::parse_str(id).map_err(|_| ErrorDto::validation("Invalid FTP operation ID"))
}
fn cancel_operation(
    active: &Mutex<Option<ActiveOperation>>,
    id: uuid::Uuid,
) -> Result<bool, ErrorDto> {
    let guard = active
        .lock()
        .map_err(|_| fail("FTP cancellation state unavailable"))?;
    if let Some(operation) = guard.as_ref().filter(|operation| operation.id == id) {
        operation.token.cancel();
        Ok(true)
    } else {
        Ok(false)
    }
}
struct Active<'a>(&'a Mutex<Option<ActiveOperation>>, uuid::Uuid);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.0.lock() {
            if slot
                .as_ref()
                .is_some_and(|operation| operation.id == self.1)
            {
                *slot = None;
            }
        }
    }
}

async fn execute(
    slot: &mut Option<Control>,
    request: Request,
    progress: &transfer::Progress,
    token: &CancellationToken,
) -> Result<Reply, ErrorDto> {
    match request {
        Request::Connect {
            host,
            port,
            username,
            password,
            authorized,
            cleartext,
            mode,
            initial_remote,
        } => {
            let password = Zeroizing::new(password);
            if slot.is_some() {
                return Err(fail("Disconnect the current FTP session first"));
            }
            if let Some(directory) = initial_remote.as_deref() {
                remote_path(directory)?;
                if !directory.starts_with('/') {
                    return Err(ErrorDto::validation(
                        "Initial FTP directory must be absolute",
                    ));
                }
            }
            let mut control =
                login(host, port, username, password, authorized, cleartext, mode).await?;
            if let Some(directory) = initial_remote {
                control.require("CWD", Some(&directory), &[250]).await?;
            }
            let reply = control.listing().await?;
            *slot = Some(control);
            Ok(reply)
        }
        Request::Disconnect {} => {
            // Closing the owned socket cannot affect another session.
            *slot = None;
            Ok(Reply::new("closed", false))
        }
        request => {
            let control = slot.as_mut().ok_or_else(|| fail("Connect to FTP first"))?;
            match request {
                Request::List {} => control.listing().await,
                Request::Mutate {
                    expected_directory,
                    mutation,
                } => mutation::apply(control, &expected_directory, mutation).await,
                Request::Cwd { path } => {
                    remote_path(&path)?;
                    control.require("CWD", Some(&path), &[250]).await?;
                    control.listing().await
                }
                Request::Download {
                    path,
                    destination,
                    expected_directory,
                    ..
                } => {
                    transfer::download(
                        control,
                        &path,
                        &destination,
                        &expected_directory,
                        progress,
                        token,
                    )
                    .await
                }
                Request::Upload { data } => {
                    if data.len() > FILE_LIMIT.div_ceil(3) * 4 {
                        return Err(ErrorDto::validation("FTP upload exceeds 8 MiB"));
                    }
                    let bytes = STANDARD
                        .decode(data)
                        .map_err(|_| ErrorDto::validation("Invalid FTP upload encoding"))?;
                    if bytes.len() > FILE_LIMIT {
                        return Err(ErrorDto::validation("FTP upload exceeds 8 MiB"));
                    }
                    control.upload_unique(&bytes).await
                }
                Request::UploadLocal {
                    source,
                    expected_size,
                    expected_modified,
                    expected_directory,
                    ..
                } => {
                    transfer::upload(
                        control,
                        &source,
                        expected_size,
                        expected_modified,
                        &expected_directory,
                        progress,
                        token,
                    )
                    .await
                }
                _ => Err(ErrorDto::validation("Invalid FTP operation")),
            }
        }
    }
}

#[tauri::command]
pub async fn ftp_action(
    operation_id: String,
    request: Request,
    state: State<'_, FtpState>,
) -> Result<Reply, ErrorDto> {
    run_action(state, &operation_id, async { Ok(request) }).await
}

pub(crate) async fn run_action(
    state: State<'_, FtpState>,
    id: &str,
    request: impl std::future::Future<Output = Result<Request, ErrorDto>> + Send,
) -> Result<Reply, ErrorDto> {
    let id = operation_id(id)?;
    let mut session = state.session.try_lock().map_err(|_| ErrorDto {
        code: "conflict",
        message: "FTP operation already running",
        retryable: true,
    })?;
    let token = state.shutdown.child_token();
    if token.is_cancelled() {
        return Err(ErrorDto {
            code: "cancelled",
            message: "Application is closing",
            retryable: false,
        });
    }
    {
        let mut active = state
            .active
            .lock()
            .map_err(|_| fail("FTP cancellation state unavailable"))?;
        *active = Some(ActiveOperation {
            id,
            token: token.clone(),
        });
    }
    let _active = Active(&state.active, id);
    // Own the control connection for this operation. Cancellation/drop cannot
    // accidentally return a partially consumed control channel to the session.
    let mut owned = session.take();
    let request = tokio::select! {
        biased;
        _=token.cancelled()=>return Err(ErrorDto{code:"cancelled",message:"FTP operation cancelled",retryable:true}),
        r=tokio::time::timeout(Duration::from_secs(60),request)=>r.map_err(|_|ErrorDto{code:"timeout",message:"FTP request timed out",retryable:true})??
    };
    let transfer_meta = match &request {
        Request::Download { transfer_id, .. } => Some((transfer_id.clone(), None)),
        Request::UploadLocal {
            transfer_id,
            expected_size,
            ..
        } => Some((transfer_id.clone(), Some(*expected_size))),
        _ => None,
    };
    let _finish = if let Some((id, total)) = transfer_meta.as_ref() {
        state.progress.begin(id.clone(), *total)?;
        Some(transfer::Finish(&state.progress))
    } else {
        None
    };
    let seconds = if transfer_meta.is_some() { 600 } else { 60 };
    let outcome = tokio::select! {
        biased;
        _=token.cancelled()=>Err(ErrorDto{code:"cancelled",message:"FTP operation cancelled; transfer outcome may be uncertain",retryable:true}),
        r=tokio::time::timeout(Duration::from_secs(seconds),execute(&mut owned,request,&state.progress,&token))=>match r{
            Ok(result)=>result,
            Err(_)=>Err(ErrorDto{code:"timeout",message:"FTP operation timed out; transfer outcome may be uncertain",retryable:true})
        }
    };
    if transfer_meta.is_some() {
        state.progress.finish(match &outcome {
            Ok(_) => "completed",
            Err(e) if e.code == "cancelled" => "cancelled",
            Err(_) => "failed",
        });
    }
    if outcome.is_ok() && !state.shutdown.is_cancelled() {
        *session = owned;
    }
    outcome
}
#[tauri::command]
pub fn ftp_transfer_progress(
    state: State<'_, FtpState>,
) -> Result<Option<transfer::Snapshot>, ErrorDto> {
    state.progress.snapshot()
}

#[tauri::command]
pub fn ftp_cancel(id: String, state: State<'_, FtpState>) -> Result<bool, ErrorDto> {
    cancel_operation(&state.active, operation_id(&id)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_matches_only_the_current_operation() {
        let state = FtpState::default();
        let old = uuid::Uuid::new_v4();
        let current = uuid::Uuid::new_v4();
        let token = CancellationToken::new();
        assert!(!cancel_operation(&state.active, current).unwrap());
        *state.active.lock().unwrap() = Some(ActiveOperation {
            id: current,
            token: token.clone(),
        });
        assert!(!cancel_operation(&state.active, old).unwrap());
        assert!(!token.is_cancelled());
        drop(Active(&state.active, old));
        assert!(cancel_operation(&state.active, current).unwrap());
        assert!(token.is_cancelled());
        drop(Active(&state.active, current));
        assert!(!cancel_operation(&state.active, current).unwrap());
        assert!(operation_id("not-a-uuid").is_err());
    }
    #[test]
    fn ftp_wire_contract_rejects_wrong_field_names() {
        let valid = serde_json::json!({
            "action":"download", "path":"/sample.txt", "destination":"sample.txt",
            "expectedDirectory":"/", "transferId":"fixture"
        });
        assert!(matches!(
            serde_json::from_value::<Request>(valid.clone()).unwrap(),
            Request::Download { .. }
        ));
        let mut wrong = valid;
        wrong["expected_directory"] = wrong["expectedDirectory"].clone();
        wrong.as_object_mut().unwrap().remove("expectedDirectory");
        assert!(serde_json::from_value::<Request>(wrong).is_err());
        assert!(serde_json::from_value::<Request>(
            serde_json::json!({"action":"list","unknown":true})
        )
        .is_err());
    }
    #[test]
    fn shutdown_cancels_current_and_future_ftp_tokens() {
        let state = FtpState::default();
        let child = state.shutdown.child_token();
        assert!(!child.is_cancelled());
        state.stop_on_exit();
        state.stop_on_exit();
        assert!(child.is_cancelled());
        assert!(state.shutdown.child_token().is_cancelled());
        assert!(state.session.try_lock().unwrap().is_none());
    }
    #[test]
    fn passive_and_quoted_replies() {
        assert_eq!(
            epsv("Entering Extended Passive Mode (|||50123|)"),
            Some(50123)
        );
        assert_eq!(
            pasv("Entering Passive Mode (203,0,113,2,195,203)"),
            Some(50123)
        );
        assert_eq!(epsv("(|||99999|)"), None);
        assert_eq!(pasv("(1,2,3,4,256,1)"), None);
        assert_eq!(
            quoted_path("\"/some \"\"path\"\"\" is current").as_deref(),
            Some("/some \"path\"")
        );
        assert_eq!(reply_code(b"220-Welcome"), Some((220, b'-')));
        assert!(reply_code(b"220x").is_none());
    }
    #[tokio::test]
    async fn loopback_passive_listing_ignores_advertised_host() {
        use tokio::net::TcpListener;
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        let server_task = tokio::spawn(async move {
            let (stream, _) = server.accept().await.unwrap();
            let mut io = BufReader::new(stream);
            io.get_mut()
                .write_all(b"220-Welcome\r\n220 Ready\r\n")
                .await
                .unwrap();
            for (expected, response) in [
                ("USER test\r\n", "331 Password required\r\n"),
                ("PASS synthetic\r\n", "230 Login successful\r\n"),
                ("TYPE I\r\n", "200 Binary\r\n"),
                ("PWD\r\n", "257 \"/\" current\r\n"),
                ("EPSV\r\n", "500 Unsupported\r\n"),
            ] {
                let mut line = String::new();
                io.read_line(&mut line).await.unwrap();
                assert_eq!(line, expected);
                io.get_mut().write_all(response.as_bytes()).await.unwrap();
            }
            let mut line = String::new();
            io.read_line(&mut line).await.unwrap();
            assert_eq!(line, "PASV\r\n");
            // TEST-NET address is not dialed: actual peer is loopback.
            let r = format!(
                "227 Entering Passive Mode (192,0,2,99,{},{})\r\n",
                data_port / 256,
                data_port % 256
            );
            io.get_mut().write_all(r.as_bytes()).await.unwrap();
            let (mut socket, _) = data.accept().await.unwrap();
            line.clear();
            io.read_line(&mut line).await.unwrap();
            assert_eq!(line, "MLSD\r\n");
            io.get_mut().write_all(b"150 Transfer\r\n").await.unwrap();
            socket
                .write_all(b"type=file;size=3; test.txt\r\n")
                .await
                .unwrap();
            socket.shutdown().await.unwrap();
            drop(socket);
            io.get_mut().write_all(b"226 Done\r\n").await.unwrap();
        });
        let client = async {
            let mut control = login(
                "127.0.0.1".into(),
                port,
                "test".into(),
                Zeroizing::new("synthetic".into()),
                true,
                true,
                Mode::Plain,
            )
            .await
            .unwrap();
            let result = control.listing().await.unwrap();
            assert_eq!(result.entries[0].name, "test.txt");
            assert_eq!(result.entries[0].size, Some(3));
            server_task.await.unwrap();
        };
        tokio::time::timeout(Duration::from_secs(5), client)
            .await
            .unwrap();
    }
    #[tokio::test]
    async fn explicit_tls_refusal_never_sends_credentials() {
        use tokio::net::TcpListener;
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let (socket, _) = server.accept().await.unwrap();
            let mut io = BufReader::new(socket);
            io.get_mut().write_all(b"220 Ready\r\n").await.unwrap();
            let mut line = String::new();
            io.read_line(&mut line).await.unwrap();
            assert_eq!(line, "AUTH TLS\r\n");
            io.get_mut()
                .write_all(b"502 Not implemented\r\n")
                .await
                .unwrap();
            line.clear();
            assert_eq!(io.read_line(&mut line).await.unwrap(), 0);
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            assert!(login(
                "127.0.0.1".into(),
                port,
                "fixture".into(),
                Zeroizing::new("synthetic".into()),
                true,
                false,
                Mode::Explicit
            )
            .await
            .is_err());
            task.await.unwrap();
        })
        .await
        .unwrap();
    }
    #[test]
    fn listing_and_injection() {
        let (rows,limited)=mlsd(b"type=cdir; .\r\ntype=dir; folder\r\ntype=file;size=42; file name.txt\r\ntype=file; ../bad\r\n").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].size, Some(42));
        assert!(limited);
        assert!(remote_path("x\r\nDELE x").is_err());
        assert!(remote_path("-option").is_err());
        let (rows, limited) = mlsd(b"type=cdir; .\r\ntype=pdir; ..\r\n").unwrap();
        assert!(rows.is_empty());
        assert!(!limited);
        assert!(mlsd(b"size=1; missing-type\r\n").unwrap().1);
    }
}
