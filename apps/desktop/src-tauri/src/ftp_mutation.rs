//! Single-object FTP mutations. FTP has no atomic no-replace rename primitive.
use super::{fail, mlsd, quoted_path, safe, Control, Reply, LIST_LIMIT};
use netstudio_core::ErrorDto;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Mutation {
    Mkdir {
        name: String,
    },
    Rename {
        source: String,
        destination: String,
        confirmation: String,
    },
    Delete {
        name: String,
        confirmation: String,
    },
}

fn name(value: &str) -> Result<(), ErrorDto> {
    if !safe(value, 255)
        || value.starts_with('-')
        || value.contains('/')
        || value.contains('\\')
        || matches!(value, "." | "..")
        || value.trim() != value
    {
        return Err(ErrorDto::validation(
            "Enter one FTP filename without path separators",
        ));
    }
    Ok(())
}
fn full(directory: &str, leaf: &str) -> String {
    format!("{}/{}", directory.trim_end_matches('/'), leaf)
}
fn validate(directory: &str, mutation: &Mutation) -> Result<(), ErrorDto> {
    if !safe(directory, 2048) || !directory.starts_with('/') {
        return Err(ErrorDto::validation(
            "Verified absolute FTP directory required",
        ));
    }
    match mutation {
        Mutation::Mkdir { name: n } => name(n),
        Mutation::Rename {
            source,
            destination,
            confirmation,
        } => {
            name(source)?;
            name(destination)?;
            if source.eq_ignore_ascii_case(destination)
                || confirmation != &full(directory, destination)
            {
                return Err(ErrorDto::validation(
                    "Enter exact new full path to confirm rename",
                ));
            }
            Ok(())
        }
        Mutation::Delete {
            name: n,
            confirmation,
        } => {
            name(n)?;
            if confirmation != &full(directory, n) {
                return Err(ErrorDto::validation(
                    "Enter exact full path to confirm deletion",
                ));
            }
            Ok(())
        }
    }
}
pub(super) async fn apply(
    control: &mut Control,
    directory: &str,
    mutation: Mutation,
) -> Result<Reply, ErrorDto> {
    validate(directory, &mutation)?;
    let listing = control.listing().await?;
    // A raw LIST, partial MLSD or unknown directory cannot support safe checks.
    if listing.directory.as_deref() != Some(directory)
        || listing.limited
        || listing.raw_listing.is_some()
    {
        return Err(fail(
            "Complete MLSD listing of the selected directory required",
        ));
    }
    let exists = |name: &str| {
        listing
            .entries
            .iter()
            .any(|e| e.name.eq_ignore_ascii_case(name))
    };
    let kind = |name: &str| {
        let mut rows = listing.entries.iter().filter(|e| e.name == name);
        let result = rows.next().map(|e| e.kind);
        if rows.next().is_some() {
            None
        } else {
            result
        }
    };
    match &mutation {
        Mutation::Mkdir { name } => {
            if exists(name) {
                return Err(fail("FTP destination already exists"));
            }
        }
        Mutation::Rename {
            source,
            destination,
            ..
        } => {
            if !matches!(kind(source), Some("file" | "directory")) || exists(destination) {
                return Err(fail("FTP source unavailable or destination already exists"));
            }
        }
        Mutation::Delete { name, .. } => {
            if !matches!(kind(name), Some("file" | "directory")) {
                return Err(fail("FTP source unavailable or unsupported"));
            }
        }
    }
    let pwd = control.require("PWD", None, &[257]).await?;
    if quoted_path(&pwd.text).as_deref() != Some(directory) {
        return Err(fail("FTP directory changed"));
    }
    // No automatic retry: a lost reply can leave the remote outcome uncertain.
    match mutation {
        Mutation::Mkdir { name } => {
            control.require("MKD", Some(&name), &[257]).await?;
        }
        Mutation::Rename {
            source,
            destination,
            ..
        } => {
            control.require("RNFR", Some(&source), &[350]).await?;
            control.require("RNTO", Some(&destination), &[250]).await?;
        }
        Mutation::Delete { name, .. } => {
            if kind(&name) == Some("directory") {
                let data = control
                    .receive("MLSD", Some(&name), LIST_LIMIT)
                    .await?
                    .ok_or_else(|| fail("Cannot verify empty FTP directory"))?;
                let (rows, limited) = mlsd(&data)?;
                if limited || !rows.is_empty() {
                    return Err(fail("FTP directory is not verified empty"));
                }
                control.require("RMD", Some(&name), &[250]).await?;
            } else {
                control.require("DELE", Some(&name), &[250]).await?;
            }
        }
    }
    // A failure refreshing after the mutation is not proof of failure of the mutation.
    control.listing().await.map_err(|_| {
        fail("FTP operation acknowledged, but directory refresh failed; reconnect and inspect")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_path_injection_and_requires_exact_confirmation() {
        for invalid in ["..", "a/b", "a\\b", "-a", "a\r\nDELE b", " a"] {
            assert!(name(invalid).is_err());
        }
        assert!(validate("/lab", &Mutation::Mkdir { name: "new".into() }).is_ok());
        assert!(validate(
            "/lab",
            &Mutation::Rename {
                source: "a".into(),
                destination: "b".into(),
                confirmation: "/lab/b".into()
            }
        )
        .is_ok());
        assert!(validate(
            "/lab",
            &Mutation::Rename {
                source: "a".into(),
                destination: "A".into(),
                confirmation: "/lab/A".into()
            }
        )
        .is_err());
        assert!(validate(
            "/lab",
            &Mutation::Delete {
                name: "a".into(),
                confirmation: "a".into()
            }
        )
        .is_err());
        assert!(validate(
            "/",
            &Mutation::Delete {
                name: "a".into(),
                confirmation: "/a".into()
            }
        )
        .is_ok());
    }
}
