use crate::{
    remote::{self, ConnectionInfo, Endpoint, RemoteState},
    AppState,
};
use netstudio_core::ErrorDto;
use netstudio_storage::{SshProfile, Store};
use serde::Deserialize;
use std::{
    net::IpAddr,
    sync::{Arc, Mutex},
};
use tauri::State;
use zeroize::Zeroizing;

#[derive(Clone, Default)]
pub struct ProfileState(Arc<Mutex<()>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProfile {
    name: String,
    host: IpAddr,
    port: u16,
    username: String,
    fingerprint: String,
    verified: bool,
    remember_password: bool,
    #[serde(default = "default_auth_method")]
    auth_method: String,
    password: Option<String>,
}

fn default_auth_method() -> String {
    "password".into()
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasswordMode {
    Keep,
    Replace,
    Remove,
}

fn failure(code: &'static str, message: &'static str) -> ErrorDto {
    ErrorDto {
        code,
        message,
        retryable: true,
    }
}

fn name(value: &str) -> Result<String, ErrorDto> {
    let value = value.trim();
    if value.is_empty() || value.len() > 128 || value.chars().any(char::is_control) {
        return Err(ErrorDto::validation("Enter a profile name up to 128 bytes"));
    }
    Ok(value.to_owned())
}

fn profile(store: &Store, id: &str) -> Result<SshProfile, ErrorDto> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(ErrorDto::validation("Invalid profile ID"));
    }
    store
        .ssh_profile(id)
        .map_err(|_| ErrorDto::storage())?
        .ok_or_else(|| ErrorDto::validation("Profile not found"))
}

// The credential is bound to the exact identity as well as the random ID.
// A changed host, user, port or pin in SQLite cannot retrieve the old secret.
#[cfg(any(windows, test))]
fn credential_identity(p: &SshProfile) -> Result<String, ErrorDto> {
    serde_json::to_string(&(&p.id, &p.host, p.port, &p.username, &p.fingerprint))
        .map_err(|_| failure("credential", "Cannot identify Windows credential"))
}

#[cfg(windows)]
fn entry(p: &SshProfile) -> Result<keyring::Entry, ErrorDto> {
    keyring::Entry::new("NetStudio.SSH.v1", &credential_identity(p)?)
        .map_err(|_| failure("credential", "Windows Credential Manager unavailable"))
}

fn save_secret(p: &SshProfile, password: &str) -> Result<(), ErrorDto> {
    if !remote::valid_password(password) || password.encode_utf16().count() > 512 {
        return Err(ErrorDto::validation(
            "Saved password must contain 1–512 UTF-16 units",
        ));
    }
    #[cfg(windows)]
    return entry(p)?
        .set_password(password)
        .map_err(|_| failure("credential", "Could not save Windows credential"));
    #[cfg(not(windows))]
    {
        let _ = p;
        Err(failure(
            "unsupported",
            "Credential storage requires Windows",
        ))
    }
}

fn load_secret(p: &SshProfile) -> Result<Zeroizing<String>, ErrorDto> {
    #[cfg(windows)]
    return entry(p)?.get_password().map(Zeroizing::new).map_err(|_| {
        failure(
            "credential",
            "Saved password unavailable; update it in settings",
        )
    });
    #[cfg(not(windows))]
    {
        let _ = p;
        Err(failure(
            "unsupported",
            "Credential storage requires Windows",
        ))
    }
}

fn remove_secret(p: &SshProfile) -> Result<(), ErrorDto> {
    #[cfg(windows)]
    {
        match entry(p)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(failure("credential", "Could not remove Windows credential")),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = p;
        Err(failure(
            "unsupported",
            "Credential storage requires Windows",
        ))
    }
}

async fn serialized<T: Send + 'static>(
    state: ProfileState,
    store: Store,
    action: impl FnOnce(Store) -> Result<T, ErrorDto> + Send + 'static,
) -> Result<T, ErrorDto> {
    tokio::task::spawn_blocking(move || {
        let _guard = state
            .0
            .lock()
            .map_err(|_| failure("internal", "Profile store unavailable"))?;
        action(store)
    })
    .await
    .map_err(|_| failure("internal", "Profile worker failed"))?
}

#[tauri::command]
pub async fn ssh_profiles_list(
    app: State<'_, AppState>,
    state: State<'_, ProfileState>,
) -> Result<Vec<SshProfile>, ErrorDto> {
    serialized(state.inner().clone(), app.store.clone(), |store| {
        store.ssh_profiles().map_err(|_| ErrorDto::storage())
    })
    .await
}

#[tauri::command]
pub async fn ssh_profile_create(
    request: NewProfile,
    app: State<'_, AppState>,
    state: State<'_, ProfileState>,
) -> Result<SshProfile, ErrorDto> {
    let password = request.password.map(Zeroizing::new);
    let p = SshProfile {
        id: uuid::Uuid::new_v4().to_string(),
        name: name(&request.name)?,
        host: request.host.to_string(),
        port: request.port,
        username: request.username,
        fingerprint: request.fingerprint,
        remember_password: request.remember_password,
        auth_method: request.auth_method,
    };
    if !matches!(p.auth_method.as_str(), "password" | "key")
        || (p.auth_method == "key" && p.remember_password)
    {
        return Err(ErrorDto::validation(
            "Invalid profile authentication method",
        ));
    }
    if !request.verified
        || !remote::valid_fingerprint(&p.fingerprint)
        || !remote::valid_username(&p.username)
    {
        return Err(ErrorDto::validation(
            "Independently verify server fingerprint and enter username",
        ));
    }
    remote::validate_endpoint(&Endpoint {
        host: request.host,
        port: p.port,
        authorized: true,
    })?;
    if !p.remember_password && password.is_some() {
        return Err(ErrorDto::validation(
            "Password supplied without save consent",
        ));
    }
    serialized(state.inner().clone(), app.store.clone(), move |store| {
        // Insert metadata first, so a failed credential operation cannot leave an
        // unreferenced credential. Failure leaves a profile with no saved password.
        let mut p = p;
        let remember = p.remember_password;
        p.remember_password = false;
        if remember
            && password.as_ref().is_none_or(|s| {
                !remote::valid_password(s.as_str()) || s.encode_utf16().count() > 512
            })
        {
            return Err(ErrorDto::validation(
                "Valid password required when saving is enabled",
            ));
        }
        store
            .ssh_profile_insert(&p)
            .map_err(|_| ErrorDto::storage())?;
        if remember {
            let secret = password
                .as_ref()
                .ok_or_else(|| ErrorDto::validation("Password required"))?;
            save_secret(&p, secret.as_str())?;
            if store
                .ssh_profile_update(&p.id, &p.name, true, "password")
                .is_err()
            {
                remove_secret(&p)?;
                return Err(ErrorDto::storage());
            }
            p.remember_password = true;
        }
        Ok(p)
    })
    .await
}

#[tauri::command]
pub async fn ssh_profile_update(
    id: String,
    label: String,
    mode: PasswordMode,
    auth_method: String,
    password: Option<String>,
    app: State<'_, AppState>,
    state: State<'_, ProfileState>,
) -> Result<SshProfile, ErrorDto> {
    let password = password.map(Zeroizing::new);
    let label = name(&label)?;
    serialized(state.inner().clone(), app.store.clone(), move |store| {
        let mut p = profile(&store, &id)?;
        if !matches!(&mode, PasswordMode::Replace) && password.is_some() {
            return Err(ErrorDto::validation("Unexpected password"));
        }
        if !matches!(auth_method.as_str(), "password" | "key")
            || (auth_method == "key" && matches!(&mode, PasswordMode::Replace))
            || (auth_method == "key" && p.remember_password && matches!(&mode, PasswordMode::Keep))
        {
            return Err(ErrorDto::validation(
                "Select a compatible authentication and password mode",
            ));
        }
        match mode {
            PasswordMode::Keep => {}
            PasswordMode::Replace => {
                let secret = password
                    .as_ref()
                    .ok_or_else(|| ErrorDto::validation("Password required"))?;
                save_secret(&p, secret.as_str())?;
                p.remember_password = true;
            }
            PasswordMode::Remove => {
                remove_secret(&p)?;
                p.remember_password = false;
            }
        }
        p.name = label;
        p.auth_method = auth_method;
        store
            .ssh_profile_update(&p.id, &p.name, p.remember_password, &p.auth_method)
            .map_err(|_| ErrorDto::storage())?;
        Ok(p)
    })
    .await
}

#[tauri::command]
pub async fn ssh_profile_delete(
    id: String,
    app: State<'_, AppState>,
    state: State<'_, ProfileState>,
) -> Result<(), ErrorDto> {
    serialized(state.inner().clone(), app.store.clone(), move |store| {
        let p = profile(&store, &id)?;
        // Remove even if the flag is false, to clean up a partial save.
        remove_secret(&p)?;
        store
            .ssh_profile_delete(&id)
            .map_err(|_| ErrorDto::storage())
    })
    .await
}

#[tauri::command]
pub async fn ssh_connect_saved(
    id: String,
    authorized: bool,
    password: Option<String>,
    app: State<'_, AppState>,
    profiles: State<'_, ProfileState>,
    state: State<'_, RemoteState>,
) -> Result<ConnectionInfo, ErrorDto> {
    let password = password.map(Zeroizing::new);
    if !authorized {
        return Err(ErrorDto::validation(
            "Confirm authorization for this connection",
        ));
    }
    let (p, secret) = serialized(profiles.inner().clone(), app.store.clone(), move |store| {
        let p = profile(&store, &id)?;
        let secret = match password {
            Some(value) => value,
            None if p.remember_password => load_secret(&p)?,
            None => return Err(ErrorDto::validation("Enter the password for this profile")),
        };
        Ok((p, secret))
    })
    .await?;
    let endpoint = Endpoint {
        host: p
            .host
            .parse()
            .map_err(|_| ErrorDto::validation("Invalid saved IP address"))?,
        port: p.port,
        authorized,
    };
    remote::connect_verified(
        state.inner().clone(),
        endpoint,
        p.username,
        secret,
        p.fingerprint,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_identity_changes_with_endpoint_user_and_pin() {
        let p = SshProfile {
            id: "fixture".into(),
            name: "Lab".into(),
            host: "192.0.2.1".into(),
            port: 22,
            username: "tester".into(),
            fingerprint: "pin".into(),
            remember_password: false,
            auth_method: "password".into(),
        };
        let original = credential_identity(&p).unwrap();
        let mut changed = p.clone();
        changed.name = "Renamed".into();
        assert_eq!(credential_identity(&changed).unwrap(), original);
        changed.port = 2222;
        assert_ne!(credential_identity(&changed).unwrap(), original);
        changed = p.clone();
        changed.host = "192.0.2.2".into();
        assert_ne!(credential_identity(&changed).unwrap(), original);
        changed = p.clone();
        changed.username = "other".into();
        assert_ne!(credential_identity(&changed).unwrap(), original);
        changed = p;
        changed.fingerprint = "different".into();
        assert_ne!(credential_identity(&changed).unwrap(), original);
    }
}
