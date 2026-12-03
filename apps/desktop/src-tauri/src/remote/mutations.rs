use super::{error, valid_name, validate_path, with_remote, RemoteState};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use ssh2::{ErrorCode, FileStat, RenameFlags, Sftp};
use std::path::Path;
use tauri::State;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Mkdir,
    Move,
    Delete,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    File,
    Directory,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    connection_id: String,
    operation: Operation,
    source: Option<String>,
    destination: Option<String>,
    expected_kind: Option<Kind>,
    expected_size: Option<u64>,
    expected_modified: Option<u64>,
    confirmed: bool,
    delete_confirmation: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    state: &'static str,
    message: &'static str,
}

// Canonical lexical form only; never mutate root, dot components or links.
pub(super) fn components(raw: &str) -> Result<Vec<&str>, ErrorDto> {
    validate_path(raw)?;
    if !raw.starts_with('/') || raw.ends_with('/') || raw.len() > 4096 {
        return Err(ErrorDto::validation(
            "Select a non-root absolute path without trailing slash",
        ));
    }
    let parts: Vec<_> = raw[1..].split('/').collect();
    if parts.len() > 32
        || !parts
            .iter()
            .all(|part| valid_name(part) && part.len() <= 255)
    {
        return Err(ErrorDto::validation("Invalid path component or depth"));
    }
    Ok(parts)
}

fn validate(request: &Request) -> Result<(), ErrorDto> {
    if !request.confirmed {
        return Err(ErrorDto::validation("Confirm the exact file operation"));
    }
    match request.operation {
        Operation::Mkdir
            if request.source.is_none()
                && request.expected_kind.is_none()
                && request.delete_confirmation.is_none() =>
        {
            components(
                request
                    .destination
                    .as_deref()
                    .ok_or_else(|| ErrorDto::validation("Destination required"))?,
            )?;
        }
        Operation::Move | Operation::Delete => {
            let source = request
                .source
                .as_deref()
                .ok_or_else(|| ErrorDto::validation("Source required"))?;
            components(source)?;
            if request.expected_kind.is_none()
                || request.expected_modified.is_none()
                || (request.expected_kind == Some(Kind::File) && request.expected_size.is_none())
            {
                return Err(ErrorDto::validation(
                    "Refresh source metadata before mutation",
                ));
            }
            match request.operation {
                Operation::Move => {
                    let target = request
                        .destination
                        .as_deref()
                        .ok_or_else(|| ErrorDto::validation("Destination required"))?;
                    components(target)?;
                    if target == source
                        || target.starts_with(&format!("{source}/"))
                        || request.delete_confirmation.is_some()
                    {
                        return Err(ErrorDto::validation("Invalid move destination"));
                    }
                }
                Operation::Delete => {
                    if request.destination.is_some()
                        || request.delete_confirmation.as_deref() != Some(source)
                    {
                        return Err(ErrorDto::validation(
                            "Type the exact source path to confirm permanent deletion",
                        ));
                    }
                }
                _ => unreachable!(),
            }
        }
        _ => return Err(ErrorDto::validation("Invalid operation arguments")),
    }
    Ok(())
}

pub(super) fn check_parents(sftp: &Sftp, raw: &str) -> Result<(), ErrorDto> {
    let parts = components(raw)?;
    let mut path = String::new();
    for part in parts.iter().take(parts.len() - 1) {
        path.push('/');
        path.push_str(part);
        let stat = sftp
            .lstat(Path::new(&path))
            .map_err(|_| error("sftp", "Cannot inspect parent directory"))?;
        if !stat.is_dir() {
            return Err(ErrorDto::validation(
                "Parent must be a real directory, not a link",
            ));
        }
    }
    Ok(())
}

fn missing(sftp: &Sftp, raw: &str) -> Result<(), ErrorDto> {
    check_parents(sftp, raw)?;
    match sftp.lstat(Path::new(raw)) {
        Err(e) if e.code() == ErrorCode::SFTP(2) => Ok(()),
        Ok(_) => Err(error(
            "exists",
            "Destination already exists; overwrite refused",
        )),
        Err(_) => Err(error("sftp", "Cannot verify destination")),
    }
}

fn matches(stat: &FileStat, request: &Request) -> bool {
    let kind = if stat.is_file() {
        Some(Kind::File)
    } else if stat.is_dir() {
        Some(Kind::Directory)
    } else {
        None
    };
    kind.is_some()
        && kind == request.expected_kind
        && stat.mtime == request.expected_modified
        && (kind != Some(Kind::File) || stat.size == request.expected_size)
}

fn check_source(sftp: &Sftp, raw: &str, request: &Request) -> Result<(), ErrorDto> {
    check_parents(sftp, raw)?;
    let stat = sftp
        .lstat(Path::new(raw))
        .map_err(|_| error("sftp", "Cannot inspect selected source"))?;
    if !matches(&stat, request) {
        return Err(error(
            "conflict",
            "Source type, size or modification time changed; refresh before retry",
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn sftp_mutate(
    request: Request,
    state: State<'_, RemoteState>,
) -> Result<Reply, ErrorDto> {
    validate(&request)?;
    with_remote(state.inner().clone(), request.connection_id.clone(), move |connection| {
        let connection = connection.as_ref().filter(|c| c.info.id == request.connection_id)
            .ok_or_else(|| error("disconnected", "SSH connection changed or disconnected"))?;
        let sftp = &connection.sftp;
        // Preflight errors occur before mutation. Once an operation has been sent,
        // a transport failure is ambiguous: do not blindly retry or undo.
        let result = match request.operation {
            Operation::Mkdir => {
                let target = request.destination.as_deref().expect("validated destination");
                missing(sftp, target)?;
                sftp.mkdir(Path::new(target), 0o700)
            }
            Operation::Move => {
                let source = request.source.as_deref().expect("validated source");
                let target = request.destination.as_deref().expect("validated destination");
                missing(sftp, target)?;
                check_source(sftp, source, &request)?;
                sftp.rename(Path::new(source), Path::new(target), Some(RenameFlags::empty()))
            }
            Operation::Delete => {
                let source = request.source.as_deref().expect("validated source");
                check_source(sftp, source, &request)?;
                if request.expected_kind == Some(Kind::Directory) {
                    // rmdir is nonrecursive and fails on a nonempty directory.
                    sftp.rmdir(Path::new(source))
                } else {
                    sftp.unlink(Path::new(source))
                }
            }
        };
        Ok(match result {
            Ok(()) => Reply { state: "completed", message: "Server acknowledged operation; refresh directory" },
            Err(_) => Reply { state: "uncertain", message: "Operation not confirmed (permission, nonempty directory or transport error); inspect source and destination before retry" },
        })
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            connection_id: "fixture".into(),
            operation: Operation::Delete,
            source: Some("/tmp/example".into()),
            destination: None,
            expected_kind: Some(Kind::File),
            expected_size: Some(5),
            expected_modified: Some(100),
            confirmed: true,
            delete_confirmation: Some("/tmp/example".into()),
        }
    }

    #[test]
    fn root_and_traversal_rejected() {
        for path in [
            "/",
            "/tmp/",
            "/tmp/../x",
            "/tmp/./x",
            "/tmp//x",
            "relative",
            "/tmp/a\\b",
        ] {
            assert!(components(path).is_err(), "{path}");
        }
        assert!(components("/tmp/имя файла").is_ok());
    }

    #[test]
    fn destructive_action_requires_exact_path_and_metadata() {
        let mut req = request();
        assert!(validate(&req).is_ok());
        req.delete_confirmation = Some("yes".into());
        assert!(validate(&req).is_err());
        req.delete_confirmation = req.source.clone();
        req.expected_modified = None;
        assert!(validate(&req).is_err());
    }

    #[test]
    fn rejects_move_inside_source() {
        let mut req = request();
        req.operation = Operation::Move;
        req.delete_confirmation = None;
        req.destination = Some("/tmp/example/sub".into());
        assert!(validate(&req).is_err());
        req.destination = Some("/tmp/other".into());
        assert!(validate(&req).is_ok());
    }
}
