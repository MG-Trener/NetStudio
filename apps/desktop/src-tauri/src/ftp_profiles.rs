//! FTP Site Manager. Metadata in SQLite, secrets in Windows Credential Manager.
use crate::{
    ftp::{self, FtpState, Mode, Reply, Request},
    AppState,
};
use netstudio_core::ErrorDto;
use netstudio_storage::{FtpProfile, Store};
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use tauri::State;
use zeroize::Zeroizing;

#[derive(Clone, Default)]
pub struct FtpProfileState(Arc<Mutex<()>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProfile {
    name: String,
    host: String,
    #[serde(default)]
    security_mode: Mode,
    port: u16,
    username: String,
    remember_password: bool,
    password: Option<String>,
    #[serde(default)]
    local_directory: String,
    #[serde(default)]
    remote_directory: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasswordMode {
    Keep,
    Replace,
    Remove,
}

fn fail(message: &'static str) -> ErrorDto {
    ErrorDto {
        code: "credential",
        message,
        retryable: true,
    }
}
fn label(value: &str) -> Result<String, ErrorDto> {
    let value = value.trim();
    if value.is_empty() || value.len() > 128 || value.chars().any(char::is_control) {
        return Err(ErrorDto::validation("Enter a profile name up to 128 bytes"));
    }
    Ok(value.to_owned())
}
fn profile(store: &Store, id: &str) -> Result<FtpProfile, ErrorDto> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(ErrorDto::validation("Invalid FTP profile ID"));
    }
    store
        .ftp_profile(id)
        .map_err(|_| ErrorDto::storage())?
        .ok_or_else(|| ErrorDto::validation("FTP profile not found"))
}
fn endpoint(host: &str, port: u16, username: &str) -> Result<String, ErrorDto> {
    if port == 0
        || username.is_empty()
        || username.len() > 256
        || username.chars().any(char::is_control)
    {
        return Err(ErrorDto::validation(
            "Enter a valid FTP host, port and username",
        ));
    }
    ftp::canonical_host(host)
}
fn directories(local: &str, remote: &str) -> Result<(), ErrorDto> {
    if !local.is_empty() {
        crate::local_files::checked_path(local)?;
    }
    if !remote.is_empty()
        && (remote.len() > 2048 || !remote.starts_with('/') || remote.chars().any(char::is_control))
    {
        return Err(ErrorDto::validation(
            "Initial remote directory must be an absolute FTP path",
        ));
    }
    Ok(())
}
fn valid_secret(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 1024
        && value.encode_utf16().count() <= 512
        && !value.chars().any(char::is_control)
}
#[cfg(any(windows, test))]
fn identity(p: &FtpProfile) -> Result<String, ErrorDto> {
    use sha2::{Digest, Sha256};
    let data = if p.security_mode == "plain" {
        // Preserve the existing v1 credential identity for migrated plain FTP sites.
        serde_json::to_vec(&(&p.id, &p.host, p.port, &p.username))
    } else {
        serde_json::to_vec(&(&p.id, &p.host, p.port, &p.username, &p.security_mode))
    }
    .map_err(|_| fail("Cannot identify FTP credential"))?;
    Ok(format!("{:x}", Sha256::digest(data)))
}
#[cfg(windows)]
fn entry(p: &FtpProfile) -> Result<keyring::Entry, ErrorDto> {
    keyring::Entry::new("NetStudio.FTP.v1", &identity(p)?)
        .map_err(|_| fail("Windows Credential Manager unavailable"))
}
fn save(p: &FtpProfile, secret: &str) -> Result<(), ErrorDto> {
    if !valid_secret(secret) {
        return Err(ErrorDto::validation(
            "Saved password must contain 1–512 UTF-16 units",
        ));
    }
    #[cfg(windows)]
    return entry(p)?
        .set_password(secret)
        .map_err(|_| fail("Cannot save FTP credential"));
    #[cfg(not(windows))]
    {
        let _ = p;
        Err(fail("Credential storage requires Windows"))
    }
}
fn load(p: &FtpProfile) -> Result<Zeroizing<String>, ErrorDto> {
    #[cfg(windows)]
    return entry(p)?
        .get_password()
        .map(Zeroizing::new)
        .map_err(|_| fail("Saved FTP password unavailable; enter it manually or update profile"));
    #[cfg(not(windows))]
    {
        let _ = p;
        Err(fail("Credential storage requires Windows"))
    }
}
fn remove(p: &FtpProfile) -> Result<(), ErrorDto> {
    #[cfg(windows)]
    return match entry(p)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(fail("Cannot remove FTP credential")),
    };
    #[cfg(not(windows))]
    {
        let _ = p;
        Err(fail("Credential storage requires Windows"))
    }
}
async fn serialized<T: Send + 'static>(
    state: FtpProfileState,
    store: Store,
    action: impl FnOnce(Store) -> Result<T, ErrorDto> + Send + 'static,
) -> Result<T, ErrorDto> {
    tokio::task::spawn_blocking(move || {
        let _lock = state
            .0
            .lock()
            .map_err(|_| fail("FTP profile store unavailable"))?;
        action(store)
    })
    .await
    .map_err(|_| fail("FTP profile worker failed"))?
}

#[tauri::command]
pub async fn ftp_profiles_list(
    app: State<'_, AppState>,
    state: State<'_, FtpProfileState>,
) -> Result<Vec<FtpProfile>, ErrorDto> {
    serialized(state.inner().clone(), app.store.clone(), |store| {
        store.ftp_profiles().map_err(|_| ErrorDto::storage())
    })
    .await
}
#[tauri::command]
pub async fn ftp_profile_create(
    request: NewProfile,
    app: State<'_, AppState>,
    state: State<'_, FtpProfileState>,
) -> Result<FtpProfile, ErrorDto> {
    let password = request.password.map(Zeroizing::new);
    let host = endpoint(&request.host, request.port, &request.username)?;
    directories(&request.local_directory, &request.remote_directory)?;
    if request.remember_password != password.is_some()
        || password.as_ref().is_some_and(|p| !valid_secret(p.as_str()))
    {
        return Err(ErrorDto::validation(
            "Provide a valid password only when password saving is selected",
        ));
    }
    let mut p = FtpProfile {
        local_directory: request.local_directory,
        remote_directory: request.remote_directory,
        id: uuid::Uuid::new_v4().to_string(),
        name: label(&request.name)?,
        host,
        security_mode: request.security_mode.as_str().into(),
        port: request.port,
        username: request.username,
        remember_password: false,
    };
    serialized(state.inner().clone(), app.store.clone(), move |store| {
        store
            .ftp_profile_insert(&p)
            .map_err(|_| ErrorDto::storage())?;
        if let Some(secret) = password {
            save(&p, secret.as_str())?;
            if store
                .ftp_profile_update(
                    &p.id,
                    &p.name,
                    true,
                    &p.local_directory,
                    &p.remote_directory,
                )
                .is_err()
            {
                remove(&p)?;
                return Err(ErrorDto::storage());
            }
            p.remember_password = true;
        }
        Ok(p)
    })
    .await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateRequest {
    id: String,
    name: String,
    mode: PasswordMode,
    password: Option<String>,
    local_directory: String,
    remote_directory: String,
}
#[tauri::command]
pub async fn ftp_profile_update(
    request: UpdateRequest,
    app: State<'_, AppState>,
    state: State<'_, FtpProfileState>,
) -> Result<FtpProfile, ErrorDto> {
    let UpdateRequest {
        id,
        name,
        mode,
        password,
        local_directory,
        remote_directory,
    } = request;
    let name = label(&name)?;
    directories(&local_directory, &remote_directory)?;
    let password = password.map(Zeroizing::new);
    if matches!(&mode, PasswordMode::Replace) != password.is_some()
        || password.as_ref().is_some_and(|p| !valid_secret(p.as_str()))
    {
        return Err(ErrorDto::validation("Invalid FTP password update"));
    }
    serialized(state.inner().clone(), app.store.clone(), move |store| {
        let mut p = profile(&store, &id)?;
        p.local_directory = local_directory;
        p.remote_directory = remote_directory;
        match mode {
            PasswordMode::Keep => {}
            PasswordMode::Replace => {
                let secret = password
                    .as_ref()
                    .ok_or_else(|| ErrorDto::validation("Password required"))?;
                save(&p, secret.as_str())?;
                if store
                    .ftp_profile_update(&p.id, &name, true, &p.local_directory, &p.remote_directory)
                    .is_err()
                {
                    if !p.remember_password {
                        remove(&p)?;
                    }
                    return Err(ErrorDto::storage());
                }
                p.name = name;
                p.remember_password = true;
                return Ok(p);
            }
            PasswordMode::Remove => {
                remove(&p)?;
                p.remember_password = false;
            }
        }
        p.name = name;
        store
            .ftp_profile_update(
                &p.id,
                &p.name,
                p.remember_password,
                &p.local_directory,
                &p.remote_directory,
            )
            .map_err(|_| ErrorDto::storage())?;
        Ok(p)
    })
    .await
}
#[tauri::command]
pub async fn ftp_profile_delete(
    id: String,
    app: State<'_, AppState>,
    state: State<'_, FtpProfileState>,
) -> Result<(), ErrorDto> {
    serialized(state.inner().clone(), app.store.clone(), move |store| {
        let p = profile(&store, &id)?;
        // Also remove an orphaned credential from a partially completed save.
        remove(&p)?;
        store
            .ftp_profile_delete(&id)
            .map_err(|_| ErrorDto::storage())
    })
    .await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedConnectRequest {
    operation_id: String,
    id: String,
    authorized: bool,
    cleartext: bool,
    password: Option<String>,
}
#[tauri::command]
pub async fn ftp_connect_saved(
    request: SavedConnectRequest,
    app: State<'_, AppState>,
    profiles: State<'_, FtpProfileState>,
    state: State<'_, FtpState>,
) -> Result<Reply, ErrorDto> {
    let SavedConnectRequest {
        operation_id,
        id,
        authorized,
        cleartext,
        password,
    } = request;
    let password = password.map(Zeroizing::new);
    if !authorized {
        return Err(ErrorDto::validation(
            "Explicit FTP access authorization required",
        ));
    }
    let profiles = profiles.inner().clone();
    let store = app.store.clone();
    ftp::run_action(state, &operation_id, async move {
        let (p, secret) = serialized(profiles, store, move |store| {
            let p = profile(&store, &id)?;
            let mode = Mode::parse(&p.security_mode)?;
            if mode == Mode::Plain && !cleartext {
                return Err(ErrorDto::validation("Cleartext FTP consent required"));
            }
            let secret = match password {
                Some(secret) => secret,
                None if p.remember_password => load(&p)?,
                None => return Err(ErrorDto::validation("Enter password for this FTP profile")),
            };
            Ok((p, secret))
        })
        .await?;
        let host = endpoint(&p.host, p.port, &p.username)?;
        let mode = Mode::parse(&p.security_mode)?;
        Ok(Request::Connect {
            host,
            port: p.port,
            username: p.username,
            password: secret.to_string(),
            authorized,
            cleartext,
            mode,
            initial_remote: (!p.remote_directory.is_empty()).then_some(p.remote_directory),
        })
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_is_bound_to_endpoint_and_user() {
        let mut p = FtpProfile {
            local_directory: String::new(),
            remote_directory: String::new(),
            security_mode: "plain".into(),
            id: "fixture".into(),
            name: "Lab".into(),
            host: "192.0.2.1".into(),
            port: 21,
            username: "test".into(),
            remember_password: true,
        };
        let original = identity(&p).unwrap();
        p.name = "Renamed".into();
        assert_eq!(identity(&p).unwrap(), original);
        p.security_mode = "explicit".into();
        assert_ne!(identity(&p).unwrap(), original);
        p.security_mode = "plain".into();
        p.port = 2121;
        assert_ne!(identity(&p).unwrap(), original);
        p.port = 21;
        p.username = "other".into();
        assert_ne!(identity(&p).unwrap(), original);
        assert!(!valid_secret("bad\r\n"));
    }
}
