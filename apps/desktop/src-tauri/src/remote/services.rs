use super::{error, with_remote, RemoteState};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use ssh2::{ExtendedData, Session};
use std::{
    io::Read,
    time::{Duration, Instant},
};
use tauri::State;

const MAX_OUTPUT: usize = 128 * 1024;
const MAX_ROWS: usize = 1000;
const PREFIX: &str = "PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C timeout 12s ";
const LIST_LOADED: &str =
    "systemctl --no-pager --no-legend --plain list-units --all --type=service";
const LIST_FILES: &str = "systemctl --no-pager --no-legend list-unit-files --type=service";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Start,
    Stop,
    Restart,
}
impl Action {
    fn verb(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActionRequest {
    connection_id: String,
    unit: String,
    action: Action,
    expected_active: String,
    expected_sub: String,
    confirmation: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    loaded: Vec<String>,
    installed: Vec<String>,
    truncated: bool,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    id: String,
    load_state: String,
    active_state: String,
    sub_state: String,
    unit_file_state: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionReply {
    state: &'static str,
    message: &'static str,
}

fn valid_unit(unit: &str) -> bool {
    unit.len() <= 200
        && unit.ends_with(".service")
        && !unit.starts_with(['-', '.'])
        && !unit.ends_with("@.service")
        && unit[..unit.len() - 8]
            .bytes()
            .any(|b| b.is_ascii_alphanumeric())
        && unit
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:@-".contains(&b))
}

fn checked_unit(unit: &str) -> Result<(), ErrorDto> {
    if !valid_unit(unit) {
        return Err(ErrorDto::validation(
            "Select an exact supported .service unit name",
        ));
    }
    Ok(())
}

fn command(session: &Session, fixed: &str) -> Result<String, ErrorDto> {
    let start = Instant::now();
    let mut channel = session
        .channel_session()
        .map_err(|_| error("ssh", "Cannot open service channel"))?;
    channel
        .handle_extended_data(ExtendedData::Ignore)
        .map_err(|_| error("ssh", "Cannot configure service channel"))?;
    channel
        .exec(&format!("{PREFIX}{fixed}"))
        .map_err(|_| error("ssh", "Service command request failed"))?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        if start.elapsed() >= Duration::from_secs(18) {
            return Err(error("timeout", "Service command deadline exceeded"));
        }
        let n = channel
            .read(&mut buffer)
            .map_err(|_| error("ssh", "Service command output unavailable"))?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > MAX_OUTPUT {
            return Err(error(
                "output_limit",
                "Service command output exceeds 128 KiB",
            ));
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    if !channel.eof() {
        return Err(error("invalid_output", "Service command interrupted"));
    }
    channel
        .wait_close()
        .map_err(|_| error("ssh", "Service channel closure unconfirmed"))?;
    let status = channel
        .exit_status()
        .map_err(|_| error("ssh", "Service exit status unavailable"))?;
    if status != 0 {
        return Err(error("ssh", "Systemd command failed or permission denied"));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn rows(raw: &str) -> (Vec<String>, bool) {
    let mut entries = raw.lines().filter(|line| !line.trim().is_empty());
    let result = entries.by_ref().take(MAX_ROWS).map(clean).collect();
    (result, entries.next().is_some())
}

fn clean(line: &str) -> String {
    line.chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .take(4096)
        .collect()
}

fn status_from(raw: &str) -> Result<Status, ErrorDto> {
    let field = |key: &str| -> Option<String> {
        raw.lines()
            .find_map(|line| {
                line.split_once('=')
                    .filter(|(k, _)| *k == key)
                    .map(|(_, v)| clean(v))
            })
            .filter(|s| !s.is_empty())
    };
    let missing = || error("invalid_output", "Incomplete systemd service status");
    let id = field("Id").ok_or_else(missing)?;
    checked_unit(&id)?;
    Ok(Status {
        id,
        load_state: field("LoadState").ok_or_else(missing)?,
        active_state: field("ActiveState").ok_or_else(missing)?,
        sub_state: field("SubState").ok_or_else(missing)?,
        unit_file_state: field("UnitFileState"),
    })
}

fn status(session: &Session, unit: &str) -> Result<Status, ErrorDto> {
    checked_unit(unit)?;
    status_from(&command(session, &format!("systemctl --no-pager --no-ask-password show --property=Id,LoadState,ActiveState,SubState,UnitFileState -- {unit}"))?)
}

#[tauri::command]
pub async fn remote_services_list(
    connection_id: String,
    state: State<'_, RemoteState>,
) -> Result<Inventory, ErrorDto> {
    with_remote(state.inner().clone(), connection_id, |connection| {
        let connection = connection
            .as_ref()
            .ok_or_else(|| error("disconnected", "Connect first"))?;
        let (loaded, a) = rows(&command(&connection._session, LIST_LOADED)?);
        let (installed, b) = rows(&command(&connection._session, LIST_FILES)?);
        Ok(Inventory {
            loaded,
            installed,
            truncated: a || b,
        })
    })
    .await
}

#[tauri::command]
pub async fn remote_service_status(
    connection_id: String,
    unit: String,
    state: State<'_, RemoteState>,
) -> Result<Status, ErrorDto> {
    checked_unit(&unit)?;
    with_remote(state.inner().clone(), connection_id, move |connection| {
        let connection = connection
            .as_ref()
            .ok_or_else(|| error("disconnected", "Connect first"))?;
        status(&connection._session, &unit)
    })
    .await
}

#[tauri::command]
pub async fn remote_service_journal(
    connection_id: String,
    unit: String,
    state: State<'_, RemoteState>,
) -> Result<String, ErrorDto> {
    checked_unit(&unit)?;
    with_remote(state.inner().clone(), connection_id, move |connection| {
        let connection = connection
            .as_ref()
            .ok_or_else(|| error("disconnected", "Connect first"))?;
        let raw = command(
            &connection._session,
            &format!("journalctl --no-pager --output=short-iso --lines=100 --unit={unit}"),
        )?;
        Ok(raw.lines().map(clean).collect::<Vec<_>>().join("\n"))
    })
    .await
}

fn validate_action(request: &ActionRequest) -> Result<(), ErrorDto> {
    checked_unit(&request.unit)?;
    if request.confirmation != format!("{} {}", request.action.verb(), request.unit)
        || request.expected_active.is_empty()
        || request.expected_active.len() > 64
        || request.expected_sub.is_empty()
        || request.expected_sub.len() > 64
    {
        return Err(ErrorDto::validation(
            "Confirm exact service and action using its current status",
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn remote_service_action(
    request: ActionRequest,
    state: State<'_, RemoteState>,
) -> Result<ActionReply, ErrorDto> {
    validate_action(&request)?;
    with_remote(
        state.inner().clone(),
        request.connection_id.clone(),
        move |connection| {
            let connection = connection
                .as_ref()
                .ok_or_else(|| error("disconnected", "Connect first"))?;
            let current = status(&connection._session, &request.unit)?;
            if current.id != request.unit
                || current.load_state != "loaded"
                || current.active_state != request.expected_active
                || current.sub_state != request.expected_sub
            {
                return Err(error(
                    "conflict",
                    "Service identity or state changed; refresh and confirm again",
                ));
            }
            // A queued job is not a successful service transition. Never retry
            // automatically, including when the SSH transport drops on restart.
            let fixed = format!(
                "systemctl --no-ask-password --no-pager --no-block {} -- {}",
                request.action.verb(),
                request.unit
            );
            Ok(match command(&connection._session, &fixed) {
                Ok(_) => ActionReply {
                    state: "queued",
                    message: "Systemd accepted the request; refresh status to verify the result",
                },
                Err(_) => ActionReply {
                    state: "uncertain",
                    message: "Action not confirmed; inspect service status before retrying",
                },
            })
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_exact_and_shell_safe() {
        for name in [
            "postgresql.service",
            "postgresql@15-main.service",
            "icm.service",
            "ssh.service",
        ] {
            assert!(valid_unit(name));
        }
        for name in [
            "",
            "-x.service",
            ".service",
            "foo@.service",
            "a*.service",
            "a;id.service",
            "a b.service",
            "a\\x20.service",
            "a/xx.service",
            "a.timer",
            "$(id).service",
        ] {
            assert!(!valid_unit(name));
        }
    }
    #[test]
    fn action_requires_exact_confirmation() {
        let mut request = ActionRequest {
            connection_id: "fixture".into(),
            unit: "fixture.service".into(),
            action: Action::Restart,
            expected_active: "active".into(),
            expected_sub: "running".into(),
            confirmation: "restart fixture.service".into(),
        };
        assert!(validate_action(&request).is_ok());
        request.confirmation = "stop fixture.service".into();
        assert!(validate_action(&request).is_err());
    }
    #[test]
    fn status_needs_structured_fields() {
        let current = status_from("Id=fixture.service\nLoadState=loaded\nActiveState=active\nSubState=running\nUnitFileState=enabled\n").unwrap();
        assert_eq!(current.active_state, "active");
        assert_eq!(current.unit_file_state.as_deref(), Some("enabled"));
        assert!(status_from("ActiveState=active\n").is_err());
    }
}
