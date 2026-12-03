use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use ssh2::{Channel, ErrorCode, ExtendedData, HashType, Session, Sftp};
use std::{
    collections::HashMap,
    io::{ErrorKind, Read, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::State;
use zeroize::Zeroizing;

pub mod editor;
pub mod monitor;
pub mod mutations;
pub mod search;
pub mod services;
pub mod tail;
pub mod transfer;

const IO_TIMEOUT: u32 = 5000;
const MAX_ROWS: usize = 1000;
const MAX_PREVIEW: usize = 128 * 1024;
const MAX_PRIVATE_KEY: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub(crate) host: IpAddr,
    pub(crate) port: u16,
    pub(crate) authorized: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectRequest {
    endpoint: Endpoint,
    username: String,
    password: Option<String>,
    private_key: Option<PrivateKeyRequest>,
    fingerprint: String,
    verified: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PrivateKeyRequest {
    data: String,
    passphrase: Option<String>,
}

enum Authentication {
    Password(Zeroizing<String>),
    PrivateKey {
        data: Zeroizing<String>,
        passphrase: Option<Zeroizing<String>>,
    },
}

fn valid_private_key(data: &str) -> bool {
    if data.len() > MAX_PRIVATE_KEY || data.contains('\0') {
        return false;
    }
    let mut lines = data.trim().lines();
    let Some(first) = lines.next() else {
        return false;
    };
    let expected_end = match first.trim_end() {
        "-----BEGIN OPENSSH PRIVATE KEY-----" => "-----END OPENSSH PRIVATE KEY-----",
        "-----BEGIN RSA PRIVATE KEY-----" => "-----END RSA PRIVATE KEY-----",
        "-----BEGIN EC PRIVATE KEY-----" => "-----END EC PRIVATE KEY-----",
        "-----BEGIN PRIVATE KEY-----" => "-----END PRIVATE KEY-----",
        "-----BEGIN ENCRYPTED PRIVATE KEY-----" => "-----END ENCRYPTED PRIVATE KEY-----",
        _ => return false,
    };
    lines
        .last()
        .is_some_and(|last| last.trim_end() == expected_end)
}

impl Authentication {
    fn from_request(
        password: Option<String>,
        private_key: Option<PrivateKeyRequest>,
    ) -> Result<Self, ErrorDto> {
        let password = password.map(Zeroizing::new);
        let private_key = private_key.map(|key| Self::PrivateKey {
            data: Zeroizing::new(key.data),
            passphrase: key.passphrase.map(Zeroizing::new),
        });
        match (password, private_key) {
            (Some(password), None) => Ok(Self::Password(password)),
            (None, Some(key)) => Ok(key),
            _ => Err(ErrorDto::validation(
                "Select exactly one SSH authentication method",
            )),
        }
    }

    fn validate(&self) -> Result<(), ErrorDto> {
        match self {
            Self::Password(password) if valid_password(password.as_str()) => Ok(()),
            Self::PrivateKey { data, passphrase }
                if valid_private_key(data.as_str())
                    && passphrase
                        .as_ref()
                        .is_none_or(|p| p.len() <= 1024 && !p.contains('\0')) =>
            {
                Ok(())
            }
            Self::PrivateKey { .. } => Err(error(
                "private_key",
                "Unsupported or invalid private key or passphrase",
            )),
            _ => Err(ErrorDto::validation("Valid SSH password required")),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    id: String,
    host: String,
    port: u16,
    username: String,
    fingerprint: String,
}

struct Connection {
    info: ConnectionInfo,
    sftp: Sftp,
    // Keep the underlying authenticated SFTP transport alive.
    _session: Session,
}

struct TerminalConnection {
    shell: Option<Shell>,
    session: Session,
}

const MAX_CONNECTIONS: usize = 8;

struct ConnectionSlot {
    connection: Mutex<Option<Connection>>,
    terminal: Mutex<Option<TerminalConnection>>,
    transfer: transfer::TransferState,
    search: search::SearchState,
}

#[derive(Clone, Default)]
pub struct RemoteState {
    slots: Arc<Mutex<HashMap<String, Arc<ConnectionSlot>>>>,
    connect_gate: Arc<Mutex<()>>,
    stopping: Arc<AtomicBool>,
}

impl RemoteState {
    fn ensure_running(&self) -> Result<(), ErrorDto> {
        if self.stopping.load(Ordering::Acquire) {
            return Err(error("cancelled", "Application is closing"));
        }
        Ok(())
    }

    fn slot(&self, id: &str) -> Result<Arc<ConnectionSlot>, ErrorDto> {
        self.ensure_running()?;
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(ErrorDto::validation("Invalid SSH connection ID"));
        }
        self.slots
            .lock()
            .map_err(|_| error("internal", "SSH registry unavailable"))?
            .get(id)
            .cloned()
            .ok_or_else(|| error("disconnected", "SSH connection closed"))
    }

    pub fn stop_on_exit(&self) {
        self.stopping.store(true, Ordering::Release);
        if let Ok(slots) = self.slots.lock() {
            for slot in slots.values() {
                slot.transfer.stop_on_exit();
                slot.search.stop_on_exit();
            }
        }
    }
}

#[derive(Serialize)]
pub struct Entry {
    name: String,
    kind: &'static str,
    size: Option<u64>,
    modified: Option<u64>,
    permissions: Option<String>,
}

#[derive(Serialize)]
pub struct Listing {
    path: String,
    rows: Vec<Entry>,
    truncated: bool,
    skipped: usize,
}

#[derive(Serialize)]
pub struct Preview {
    text: String,
    encoding: &'static str,
    truncated: bool,
}

fn error(code: &'static str, message: &'static str) -> ErrorDto {
    ErrorDto {
        code,
        message,
        retryable: true,
    }
}

pub(crate) fn validate_endpoint(endpoint: &Endpoint) -> Result<SocketAddr, ErrorDto> {
    if !endpoint.authorized
        || endpoint.port == 0
        || endpoint.host.is_unspecified()
        || endpoint.host.is_multicast()
        || matches!(endpoint.host, IpAddr::V4(ip) if ip.is_broadcast())
    {
        return Err(ErrorDto::validation(
            "Confirm an authorized unicast SSH address and port",
        ));
    }
    Ok(SocketAddr::new(endpoint.host, endpoint.port))
}

fn handshake(endpoint: &Endpoint) -> Result<Session, ErrorDto> {
    let socket = TcpStream::connect_timeout(&validate_endpoint(endpoint)?, Duration::from_secs(5))
        .map_err(|e| match e.kind() {
            ErrorKind::ConnectionRefused => error("connect_refused", "SSH TCP connection refused"),
            ErrorKind::TimedOut => error("connect_timeout", "SSH TCP connection timed out"),
            _ => error("connect", "SSH TCP connection failed"),
        })?;
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| error("connect", "Cannot configure SSH socket"))?;
    socket
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| error("connect", "Cannot configure SSH socket"))?;
    let mut session = Session::new().map_err(|_| error("ssh", "Cannot initialize SSH session"))?;
    session.set_tcp_stream(socket);
    session.set_timeout(IO_TIMEOUT);
    session
        .handshake()
        .map_err(|_| error("ssh", "SSH handshake failed"))?;
    Ok(session)
}

fn fingerprint(session: &Session) -> Result<String, ErrorDto> {
    let hash = session
        .host_key_hash(HashType::Sha256)
        .ok_or_else(|| error("host_key", "Server fingerprint unavailable"))?;
    Ok(format!("SHA256:{}", STANDARD_NO_PAD.encode(hash)))
}

pub(crate) fn valid_fingerprint(value: &str) -> bool {
    value
        .strip_prefix("SHA256:")
        .and_then(|s| STANDARD_NO_PAD.decode(s).ok())
        .is_some_and(|bytes| bytes.len() == 32)
}

fn check_pin(expected: &str, actual: &str) -> Result<(), ErrorDto> {
    if !valid_fingerprint(expected) || expected != actual {
        return Err(ErrorDto {
            code: "host_key_mismatch",
            message: "SSH host key differs from the verified fingerprint; authentication blocked",
            retryable: false,
        });
    }
    Ok(())
}

fn validate_path(path: &str) -> Result<(), ErrorDto> {
    if path.is_empty()
        || path.len() > 4096
        || (!path.starts_with('/') && path != ".")
        || path.chars().any(|c| c.is_control() || c == '\\')
        || path.split('/').any(|part| part == "..")
    {
        return Err(ErrorDto::validation(
            "Use an absolute POSIX path or . without parent traversal",
        ));
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 4096
        && !name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
}

async fn with_remote<T: Send + 'static>(
    state: RemoteState,
    connection_id: String,
    op: impl FnOnce(&mut Option<Connection>) -> Result<T, ErrorDto> + Send + 'static,
) -> Result<T, ErrorDto> {
    tokio::task::spawn_blocking(move || {
        let slot = state.slot(&connection_id)?;
        let mut guard = slot
            .connection
            .try_lock()
            .map_err(|_| error("busy", "Another remote operation is active"))?;
        if slot.transfer.is_active() || slot.search.is_active() {
            return Err(error("busy", "File operation is active on this connection"));
        }
        op(&mut guard)
    })
    .await
    .map_err(|_| error("internal", "Remote worker failed"))?
}

// Terminal traffic must never acquire the SFTP mutex or inspect file-job state.
fn terminal_operation<T>(
    state: &RemoteState,
    connection_id: &str,
    op: impl FnOnce(&mut Option<TerminalConnection>) -> Result<T, ErrorDto>,
) -> Result<T, ErrorDto> {
    let slot = state.slot(connection_id)?;
    let mut guard = slot
        .terminal
        .try_lock()
        .map_err(|_| error("busy", "Another terminal operation is active"))?;
    op(&mut guard)
}

async fn with_terminal<T: Send + 'static>(
    state: RemoteState,
    connection_id: String,
    op: impl FnOnce(&mut Option<TerminalConnection>) -> Result<T, ErrorDto> + Send + 'static,
) -> Result<T, ErrorDto> {
    tokio::task::spawn_blocking(move || terminal_operation(&state, &connection_id, op))
        .await
        .map_err(|_| error("internal", "Terminal worker failed"))?
}

#[tauri::command]
pub async fn ssh_fingerprint(
    endpoint: Endpoint,
    state: State<'_, RemoteState>,
) -> Result<String, ErrorDto> {
    let remote = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let _gate = remote
            .connect_gate
            .try_lock()
            .map_err(|_| error("busy", "Another SSH connection is opening"))?;
        remote.ensure_running()?;
        fingerprint(&handshake(&endpoint)?)
    })
    .await
    .map_err(|_| error("internal", "SSH fingerprint worker failed"))?
}

pub(crate) fn valid_username(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

pub(crate) fn valid_password(value: &str) -> bool {
    !value.is_empty() && value.len() <= 1024 && !value.contains('\0')
}

fn authenticate_pinned(
    endpoint: &Endpoint,
    username: &str,
    authentication: &Authentication,
    expected: &str,
) -> Result<Session, ErrorDto> {
    let session = handshake(endpoint)?;
    check_pin(expected, &fingerprint(&session)?)?;
    match authentication {
        Authentication::Password(password) => session
            .userauth_password(username, password.as_str())
            .map_err(|_| error("authentication", "SSH password authentication failed"))?,
        Authentication::PrivateKey { data, passphrase } => session
            .userauth_pubkey_memory(
                username,
                None,
                data.as_str(),
                passphrase.as_ref().map(|p| p.as_str()),
            )
            .map_err(|_| {
                error(
                    "key_authentication",
                    "SSH private key authentication failed",
                )
            })?,
    }
    if !session.authenticated() {
        return Err(error("authentication", "SSH authentication incomplete"));
    }
    Ok(session)
}

pub(crate) async fn connect_verified(
    state: RemoteState,
    endpoint: Endpoint,
    username: String,
    password: Zeroizing<String>,
    expected: String,
) -> Result<ConnectionInfo, ErrorDto> {
    connect_authenticated(
        state,
        endpoint,
        username,
        Authentication::Password(password),
        expected,
    )
    .await
}

async fn connect_authenticated(
    state: RemoteState,
    endpoint: Endpoint,
    username: String,
    authentication: Authentication,
    expected: String,
) -> Result<ConnectionInfo, ErrorDto> {
    tokio::task::spawn_blocking(move || {
        let _gate = state
            .connect_gate
            .try_lock()
            .map_err(|_| error("busy", "Another SSH connection is opening"))?;
        state.ensure_running()?;
        if state
            .slots
            .lock()
            .map_err(|_| error("internal", "SSH registry unavailable"))?
            .len()
            >= MAX_CONNECTIONS
        {
            return Err(error("busy", "At most eight SSH connections are allowed"));
        }
        if !valid_fingerprint(&expected) || !valid_username(&username) {
            return Err(ErrorDto::validation(
                "Verified SHA256 host key and valid credentials required",
            ));
        }
        authentication.validate()?;
        let session = authenticate_pinned(&endpoint, &username, &authentication, &expected)?;
        let sftp = session
            .sftp()
            .map_err(|_| error("sftp", "SFTP subsystem unavailable"))?;
        // libssh2 channels on one Session share a transport lock. Authenticate
        // a separate TCP/SSH transport now, without retaining a reconnect secret.
        // Publish neither connection if the second transport fails.
        state.ensure_running()?;
        let terminal_session =
            authenticate_pinned(&endpoint, &username, &authentication, &expected).map_err(|e| {
                if e.code == "host_key_mismatch" {
                    e
                } else {
                    error(
                        "terminal_connect",
                        "Independent SSH terminal connection failed",
                    )
                }
            })?;
        drop(authentication);
        let info = ConnectionInfo {
            id: uuid::Uuid::new_v4().to_string(),
            host: endpoint.host.to_string(),
            port: endpoint.port,
            username,
            fingerprint: expected,
        };
        let slot = Arc::new(ConnectionSlot {
            connection: Mutex::new(Some(Connection {
                info: info.clone(),
                sftp,
                _session: session,
            })),
            terminal: Mutex::new(Some(TerminalConnection {
                shell: None,
                session: terminal_session,
            })),
            transfer: transfer::TransferState::default(),
            search: search::SearchState::default(),
        });
        let mut slots = state
            .slots
            .lock()
            .map_err(|_| error("internal", "SSH registry unavailable"))?;
        // Recheck under the registry lock so a connection finishing during
        // shutdown cannot publish a new slot after stop_on_exit drains jobs.
        state.ensure_running()?;
        slots.insert(info.id.clone(), slot);
        Ok(info)
    })
    .await
    .map_err(|_| error("internal", "SSH connection worker failed"))?
}

#[tauri::command]
pub async fn ssh_connect(
    request: ConnectRequest,
    state: State<'_, RemoteState>,
) -> Result<ConnectionInfo, ErrorDto> {
    let authentication = Authentication::from_request(request.password, request.private_key)?;
    if !request.verified {
        return Err(ErrorDto::validation(
            "Verify the server host key before authentication",
        ));
    }
    connect_authenticated(
        state.inner().clone(),
        request.endpoint,
        request.username,
        authentication,
        request.fingerprint,
    )
    .await
}

#[tauri::command]
pub async fn ssh_disconnect(
    connection_id: String,
    state: State<'_, RemoteState>,
) -> Result<(), ErrorDto> {
    let remote = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let slot = remote.slot(&connection_id)?;
        let mut guard = slot
            .connection
            .try_lock()
            .map_err(|_| error("busy", "Remote operation is active on this connection"))?;
        if slot.transfer.is_active() || slot.search.is_active() {
            return Err(error(
                "busy",
                "Finish or cancel this connection's active jobs",
            ));
        }
        // Lock order for disconnect: files, terminal, registry. Other operations
        // never hold both transport locks. Do not remove the slot until both are held.
        let mut terminal = slot
            .terminal
            .lock()
            .map_err(|_| error("internal", "SSH terminal state unavailable"))?;
        remote
            .slots
            .lock()
            .map_err(|_| error("internal", "SSH registry unavailable"))?
            .remove(&connection_id);
        let connection = guard.take();
        let terminal_connection = terminal.take();
        drop(terminal);
        drop(guard);
        drop(terminal_connection);
        drop(connection);
        Ok(())
    })
    .await
    .map_err(|_| error("internal", "SSH disconnect worker failed"))?
}

#[tauri::command]
pub async fn ssh_status(
    connection_id: String,
    state: State<'_, RemoteState>,
) -> Result<Option<ConnectionInfo>, ErrorDto> {
    with_remote(state.inner().clone(), connection_id, |connection| {
        Ok(connection.as_ref().map(|c| c.info.clone()))
    })
    .await
}

#[tauri::command]
pub async fn sftp_list(
    connection_id: String,
    path: String,
    state: State<'_, RemoteState>,
) -> Result<Listing, ErrorDto> {
    validate_path(&path)?;
    with_remote(state.inner().clone(), connection_id, move |connection| {
        let connection = connection
            .as_ref()
            .ok_or_else(|| error("disconnected", "Connect first"))?;
        let start = Instant::now();
        let mut dir = connection
            .sftp
            .opendir(Path::new(&path))
            .map_err(|_| error("sftp", "Cannot open remote directory"))?;
        let mut result = Listing {
            path,
            rows: Vec::new(),
            truncated: false,
            skipped: 0,
        };
        for _ in 0..MAX_ROWS {
            if start.elapsed() >= Duration::from_secs(15) {
                result.truncated = true;
                break;
            }
            let (name, stat) = match dir.readdir() {
                Ok(value) => value,
                // ssh2 0.9.6 emits LIBSSH2_ERROR_FILE (-16) with this sentinel on EOF.
                Err(e) if e.code() == ErrorCode::Session(-16) && e.message() == "no more files" => {
                    return Ok(result);
                }
                Err(_) => return Err(error("sftp", "Directory read failed")),
            };
            let Some(name) = name.to_str() else {
                result.skipped += 1;
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            if !valid_name(name) {
                result.skipped += 1;
                continue;
            }
            let kind = match stat.perm.map(|p| p & 0o170000) {
                Some(0o040000) => "directory",
                Some(0o100000) => "file",
                Some(0o120000) => "symlink",
                _ => "other",
            };
            result.rows.push(Entry {
                name: name.to_owned(),
                kind,
                size: stat.size,
                modified: stat.mtime,
                permissions: stat.perm.map(|p| format!("{:04o}", p & 0o7777)),
            });
        }
        result.truncated = true;
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn sftp_preview(
    connection_id: String,
    path: String,
    state: State<'_, RemoteState>,
) -> Result<Preview, ErrorDto> {
    validate_path(&path)?;
    with_remote(state.inner().clone(), connection_id, move |connection| {
        let connection = connection
            .as_ref()
            .ok_or_else(|| error("disconnected", "Connect first"))?;
        let path = Path::new(&path);
        let stat = connection
            .sftp
            .lstat(path)
            .map_err(|_| error("sftp", "Cannot inspect remote file"))?;
        if !stat.is_file() {
            return Err(ErrorDto::validation(
                "Preview accepts regular files only; symlinks are not followed automatically",
            ));
        }
        let mut file = connection
            .sftp
            .open(path)
            .map_err(|_| error("sftp", "Cannot open remote file"))?;
        let start = Instant::now();
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 8192];
        while bytes.len() <= MAX_PREVIEW {
            if start.elapsed() >= Duration::from_secs(15) {
                return Err(error("timeout", "Remote preview deadline exceeded"));
            }
            let remaining = (MAX_PREVIEW + 1 - bytes.len()).min(buffer.len());
            let size = file
                .read(&mut buffer[..remaining])
                .map_err(|_| error("sftp", "Remote file read failed"))?;
            if size == 0 {
                break;
            }
            bytes.extend_from_slice(&buffer[..size]);
        }
        let truncated = bytes.len() > MAX_PREVIEW;
        bytes.truncate(MAX_PREVIEW);
        let valid = std::str::from_utf8(&bytes).is_ok();
        Ok(Preview {
            text: String::from_utf8_lossy(&bytes).into_owned(),
            encoding: if valid { "UTF-8" } else { "UTF-8 (lossy)" },
            truncated,
        })
    })
    .await
}

struct Shell {
    id: String,
    channel: Channel,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalSize {
    cols: u32,
    rows: u32,
}

fn valid_terminal_size(size: TerminalSize) -> bool {
    (2..=500).contains(&size.cols) && (2..=200).contains(&size.rows)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalExchange {
    #[serde(rename = "connectionId")]
    connection_id: String,
    id: String,
    input: Vec<u8>,
    size: Option<TerminalSize>,
}

#[derive(Serialize)]
pub struct TerminalReply {
    accepted: usize,
    output: Vec<u8>,
    state: &'static str,
}

#[tauri::command]
pub async fn ssh_terminal_open(
    connection_id: String,
    size: TerminalSize,
    state: State<'_, RemoteState>,
) -> Result<String, ErrorDto> {
    if !valid_terminal_size(size) {
        return Err(ErrorDto::validation("Invalid terminal dimensions"));
    }
    with_terminal(state.inner().clone(), connection_id, move |connection| {
        let connection = connection
            .as_mut()
            .ok_or_else(|| error("disconnected", "Connect first"))?;
        if connection.shell.is_some() {
            return Err(error("busy", "Close the existing terminal first"));
        }
        let mut channel = connection
            .session
            .channel_session()
            .map_err(|_| error("ssh", "Cannot open SSH channel"))?;
        channel
            .handle_extended_data(ExtendedData::Merge)
            .map_err(|_| error("ssh", "Cannot configure terminal streams"))?;
        channel
            .request_pty("xterm-256color", None, Some((size.cols, size.rows, 0, 0)))
            .map_err(|_| error("ssh", "Server refused PTY allocation"))?;
        channel
            .shell()
            .map_err(|_| error("ssh", "Server refused interactive shell"))?;
        let id = uuid::Uuid::new_v4().to_string();
        connection.shell = Some(Shell {
            id: id.clone(),
            channel,
        });
        Ok(id)
    })
    .await
}

#[tauri::command]
pub async fn ssh_terminal_exchange(
    request: TerminalExchange,
    state: State<'_, RemoteState>,
) -> Result<TerminalReply, ErrorDto> {
    if request.input.len() > 4096 || request.size.is_some_and(|size| !valid_terminal_size(size)) {
        return Err(ErrorDto::validation("Terminal input or size exceeds limit"));
    }
    let input = Zeroizing::new(request.input);
    with_terminal(
        state.inner().clone(),
        request.connection_id,
        move |connection| {
            let connection = connection
                .as_mut()
                .ok_or_else(|| error("disconnected", "Connect first"))?;
            let shell = connection
                .shell
                .as_mut()
                .filter(|shell| shell.id == request.id)
                .ok_or_else(|| error("disconnected", "Terminal is not open"))?;
            if let Some(size) = request.size {
                shell
                    .channel
                    .request_pty_size(size.cols, size.rows, None, None)
                    .map_err(|_| error("ssh", "Remote terminal resize failed"))?;
            }
            let mut result = TerminalReply {
                accepted: 0,
                output: Vec::new(),
                state: "running",
            };
            // Only the dedicated terminal transport uses this blocking-mode switch.
            // Restore blocking mode before releasing its mutex.
            connection.session.set_blocking(false);
            if !input.is_empty() {
                match shell.channel.write(input.as_slice()) {
                    Ok(count) => result.accepted = count,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(_) => result.state = "failed",
                }
            }
            if result.state == "running" {
                let mut buffer = [0u8; 32768];
                match shell.channel.read(&mut buffer) {
                    Ok(0) if shell.channel.eof() => result.state = "closed",
                    Ok(count) => result.output.extend_from_slice(&buffer[..count]),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(_) => result.state = "failed",
                }
            }
            connection.session.set_blocking(true);
            if result.state != "running" {
                connection.shell = None;
            }
            Ok(result)
        },
    )
    .await
}

#[tauri::command]
pub async fn ssh_terminal_close(
    connection_id: String,
    id: String,
    state: State<'_, RemoteState>,
) -> Result<(), ErrorDto> {
    with_terminal(state.inner().clone(), connection_id, move |connection| {
        let Some(connection) = connection.as_mut() else {
            return Ok(());
        };
        if connection
            .shell
            .as_ref()
            .is_some_and(|shell| shell.id == id)
        {
            if let Some(mut shell) = connection.shell.take() {
                shell
                    .channel
                    .close()
                    .map_err(|_| error("ssh", "Terminal close not confirmed"))?;
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_rejects_new_remote_work() {
        let remote = RemoteState::default();
        assert!(remote.ensure_running().is_ok());
        remote.stop_on_exit();
        remote.stop_on_exit();
        assert!(remote.ensure_running().is_err());
        assert!(remote.slot(&uuid::Uuid::new_v4().to_string()).is_err());
    }

    #[test]
    fn registry_requires_exact_connection_ids() {
        let remote = RemoteState::default();
        let first = uuid::Uuid::new_v4().to_string();
        let second = uuid::Uuid::new_v4().to_string();
        let fixture = || {
            Arc::new(ConnectionSlot {
                connection: Mutex::new(None),
                terminal: Mutex::new(None),
                transfer: transfer::TransferState::default(),
                search: search::SearchState::default(),
            })
        };
        {
            let mut slots = remote.slots.lock().unwrap();
            slots.insert(first.clone(), fixture());
            slots.insert(second.clone(), fixture());
        }
        let a = remote.slot(&first).unwrap();
        let b = remote.slot(&second).unwrap();
        assert!(!Arc::ptr_eq(&a, &b));
        let _locked = a.connection.lock().unwrap();
        assert!(b.connection.try_lock().is_ok());
        // A file lock in this very same logical connection cannot block PTY IPC.
        assert!(terminal_operation(&remote, &first, |_| Ok(())).is_ok());
        let terminal_locked = a.terminal.lock().unwrap();
        assert!(terminal_operation(&remote, &first, |_| Ok(())).is_err());
        assert!(terminal_operation(&remote, &second, |_| Ok(())).is_ok());
        drop(terminal_locked);
        assert!(remote.slot("invalid").is_err());
        remote.slots.lock().unwrap().remove(&first);
        assert!(remote.slot(&first).is_err());
        assert!(terminal_operation(&remote, &first, |_| Ok(())).is_err());
        assert!(remote.slot(&second).is_ok());
    }

    #[test]
    fn ssh_wire_contract_accepts_camel_case_and_rejects_unknown_fields() {
        let request = serde_json::json!({
            "endpoint":{"host":"192.0.2.1","port":22,"authorized":true},
            "username":"tester","fingerprint":"fixture","verified":true,
            "privateKey":{"data":"synthetic","passphrase":null}
        });
        let decoded: ConnectRequest = serde_json::from_value(request.clone()).unwrap();
        assert!(decoded.private_key.is_some());
        assert!(decoded.password.is_none());
        let mut wrong = request;
        wrong["private_key"] = wrong["privateKey"].clone();
        wrong.as_object_mut().unwrap().remove("privateKey");
        assert!(serde_json::from_value::<ConnectRequest>(wrong).is_err());
    }

    #[test]
    fn key_authentication_requires_one_method_and_bounded_private_key() {
        let fixture = "-----BEGIN OPENSSH PRIVATE KEY-----\nsynthetic fixture\n-----END OPENSSH PRIVATE KEY-----\n";
        let request = || PrivateKeyRequest {
            data: fixture.into(),
            passphrase: None,
        };
        assert!(Authentication::from_request(None, Some(request()))
            .unwrap()
            .validate()
            .is_ok());
        assert!(Authentication::from_request(Some("password".into()), Some(request())).is_err());
        assert!(Authentication::from_request(None, None).is_err());
        assert!(Authentication::from_request(Some("password".into()), None)
            .unwrap()
            .validate()
            .is_ok());
        assert!(!valid_private_key("ssh-ed25519 public-key"));
        assert!(!valid_private_key("PuTTY-User-Key-File-3: ssh-ed25519"));
        assert!(!valid_private_key(
            "-----BEGIN OPENSSH PRIVATE KEY-----\ninvalid"
        ));
        assert!(!valid_private_key(&"x".repeat(MAX_PRIVATE_KEY + 1)));
        let invalid = PrivateKeyRequest {
            data: fixture.into(),
            passphrase: Some("x\0y".into()),
        };
        assert!(Authentication::from_request(None, Some(invalid))
            .unwrap()
            .validate()
            .is_err());
    }

    #[test]
    fn terminal_dimensions_are_bounded() {
        assert!(valid_terminal_size(TerminalSize { cols: 80, rows: 24 }));
        assert!(!valid_terminal_size(TerminalSize { cols: 0, rows: 24 }));
        assert!(!valid_terminal_size(TerminalSize {
            cols: 501,
            rows: 24
        }));
        assert!(!valid_terminal_size(TerminalSize {
            cols: 80,
            rows: 201
        }));
    }

    #[test]
    fn host_key_pin_rejects_mismatch_before_authentication() {
        let first = format!("SHA256:{}", STANDARD_NO_PAD.encode([1u8; 32]));
        let other = format!("SHA256:{}", STANDARD_NO_PAD.encode([2u8; 32]));
        assert!(check_pin(&first, &first).is_ok());
        assert!(check_pin(&first, &other).is_err());
        assert!(check_pin("accept-all", "accept-all").is_err());
    }

    #[test]
    fn posix_paths_and_names_are_bounded() {
        for path in ["/", "/var/log", "/tmp/имя файла", "."] {
            assert!(validate_path(path).is_ok());
        }
        for path in ["", "relative", "/tmp/../etc", "/tmp/\0", "C:\\Windows"] {
            assert!(validate_path(path).is_err());
        }
        assert!(valid_name("имя файла.log"));
        assert!(!valid_name("../file"));
        assert!(!valid_name("a\\b"));
    }
}
