use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use ssh2::{Channel, ErrorCode, ExtendedData, HashType, Session, Sftp};
use std::{
    io::{ErrorKind, Read, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::State;
use zeroize::Zeroizing;

pub mod editor;
pub mod mutations;
pub mod search;
pub mod tail;
pub mod transfer;

const IO_TIMEOUT: u32 = 5000;
const MAX_ROWS: usize = 1000;
const MAX_PREVIEW: usize = 128 * 1024;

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
    password: String,
    fingerprint: String,
    verified: bool,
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
    // Keep the underlying authenticated SSH session alive.
    shell: Option<Shell>,
    session: Session,
}

#[derive(Clone, Default)]
pub struct RemoteState(Arc<Mutex<Option<Connection>>>);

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
    op: impl FnOnce(&mut Option<Connection>) -> Result<T, ErrorDto> + Send + 'static,
) -> Result<T, ErrorDto> {
    tokio::task::spawn_blocking(move || {
        let mut guard = state
            .0
            .try_lock()
            .map_err(|_| error("busy", "Another remote operation is active"))?;
        op(&mut guard)
    })
    .await
    .map_err(|_| error("internal", "Remote worker failed"))?
}

#[tauri::command]
pub async fn ssh_fingerprint(
    endpoint: Endpoint,
    state: State<'_, RemoteState>,
) -> Result<String, ErrorDto> {
    with_remote(state.inner().clone(), move |connection| {
        if connection.is_some() {
            return Err(error("busy", "Disconnect the current SSH session first"));
        }
        fingerprint(&handshake(&endpoint)?)
    })
    .await
}

pub(crate) fn valid_username(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

pub(crate) fn valid_password(value: &str) -> bool {
    !value.is_empty() && value.len() <= 1024 && !value.contains('\0')
}

pub(crate) async fn connect_verified(
    state: RemoteState,
    endpoint: Endpoint,
    username: String,
    password: Zeroizing<String>,
    expected: String,
) -> Result<ConnectionInfo, ErrorDto> {
    with_remote(state, move |connection| {
        if connection.is_some() {
            return Err(error("busy", "Disconnect the current SSH session first"));
        }
        if !valid_fingerprint(&expected)
            || !valid_username(&username)
            || !valid_password(password.as_str())
        {
            return Err(ErrorDto::validation(
                "Verified SHA256 host key and valid credentials required",
            ));
        }
        let session = handshake(&endpoint)?;
        let actual = fingerprint(&session)?;
        check_pin(&expected, &actual)?;
        session
            .userauth_password(&username, password.as_str())
            .map_err(|_| error("authentication", "SSH password authentication failed"))?;
        if !session.authenticated() {
            return Err(error("authentication", "SSH authentication incomplete"));
        }
        let sftp = session
            .sftp()
            .map_err(|_| error("sftp", "SFTP subsystem unavailable"))?;
        let info = ConnectionInfo {
            id: uuid::Uuid::new_v4().to_string(),
            host: endpoint.host.to_string(),
            port: endpoint.port,
            username,
            fingerprint: actual,
        };
        *connection = Some(Connection {
            info: info.clone(),
            sftp,
            shell: None,
            session,
        });
        Ok(info)
    })
    .await
}

#[tauri::command]
pub async fn ssh_connect(
    request: ConnectRequest,
    state: State<'_, RemoteState>,
) -> Result<ConnectionInfo, ErrorDto> {
    let password = Zeroizing::new(request.password);
    if !request.verified {
        return Err(ErrorDto::validation(
            "Verify the server host key before authentication",
        ));
    }
    connect_verified(
        state.inner().clone(),
        request.endpoint,
        request.username,
        password,
        request.fingerprint,
    )
    .await
}

#[tauri::command]
pub async fn ssh_disconnect(state: State<'_, RemoteState>) -> Result<(), ErrorDto> {
    with_remote(state.inner().clone(), |connection| {
        *connection = None;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn ssh_status(state: State<'_, RemoteState>) -> Result<Option<ConnectionInfo>, ErrorDto> {
    with_remote(state.inner().clone(), |connection| {
        Ok(connection.as_ref().map(|c| c.info.clone()))
    })
    .await
}

#[tauri::command]
pub async fn sftp_list(path: String, state: State<'_, RemoteState>) -> Result<Listing, ErrorDto> {
    validate_path(&path)?;
    with_remote(state.inner().clone(), move |connection| {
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
    path: String,
    state: State<'_, RemoteState>,
) -> Result<Preview, ErrorDto> {
    validate_path(&path)?;
    with_remote(state.inner().clone(), move |connection| {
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
    size: TerminalSize,
    state: State<'_, RemoteState>,
) -> Result<String, ErrorDto> {
    if !valid_terminal_size(size) {
        return Err(ErrorDto::validation("Invalid terminal dimensions"));
    }
    with_remote(state.inner().clone(), move |connection| {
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
    with_remote(state.inner().clone(), move |connection| {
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
        // All SFTP and terminal calls share the same mutex. Restore blocking
        // mode before another operation can acquire the session.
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
    })
    .await
}

#[tauri::command]
pub async fn ssh_terminal_close(id: String, state: State<'_, RemoteState>) -> Result<(), ErrorDto> {
    with_remote(state.inner().clone(), move |connection| {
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
