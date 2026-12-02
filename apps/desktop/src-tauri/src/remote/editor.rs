use super::{error, valid_name, validate_path, with_remote, RemoteState};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ssh2::{ErrorCode, FileStat, OpenFlags, OpenType, RenameFlags, Sftp};
use std::{
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant},
};
use tauri::State;

const LIMIT: usize = 512 * 1024;
const BUDGET: Duration = Duration::from_secs(45);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    path: String,
    text: String,
    version: String,
    newline: &'static str,
    bom: bool,
    permissions: String,
}

struct Loaded {
    document: Document,
    raw: Vec<u8>,
    stat: FileStat,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveRequest {
    connection_id: String,
    path: String,
    version: String,
    text: String,
    destination: Option<String>,
    confirmed: bool,
    metadata_warning_accepted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveReply {
    state: &'static str,
    document: Option<Document>,
    backup: Option<String>,
    temporary: Option<String>,
    message: Option<&'static str>,
}

fn deadline(start: Instant) -> Result<(), ErrorDto> {
    if start.elapsed() >= BUDGET {
        return Err(error("timeout", "Editor operation deadline exceeded"));
    }
    Ok(())
}

fn file_path(raw: &str) -> Result<(), ErrorDto> {
    validate_path(raw)?;
    if !raw.starts_with('/')
        || !raw.rsplit('/').next().is_some_and(valid_name)
        || raw.split('/').any(|part| part == ".")
    {
        return Err(ErrorDto::validation("Use an absolute file path"));
    }
    Ok(())
}

fn same_stat(a: &FileStat, b: &FileStat) -> bool {
    a.is_file()
        && b.is_file()
        && a.size == b.size
        && a.mtime == b.mtime
        && a.uid == b.uid
        && a.gid == b.gid
        && a.perm == b.perm
}

fn version(raw: &[u8], stat: &FileStat) -> String {
    let mut digest = Sha256::new();
    digest.update(format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:",
        stat.size, stat.mtime, stat.uid, stat.gid, stat.perm
    ));
    digest.update(raw);
    format!("{:x}", digest.finalize())
}

fn decode(raw: &[u8]) -> Result<(String, &'static str, bool), ErrorDto> {
    let bom = raw.starts_with(&[0xef, 0xbb, 0xbf]);
    let text = std::str::from_utf8(if bom { &raw[3..] } else { raw }).map_err(|_| {
        ErrorDto::validation("Editor requires valid UTF-8; use preview for other encodings")
    })?;
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(ErrorDto::validation(
            "Binary/control-character file is not editable",
        ));
    }
    let crlf = text.matches("\r\n").count();
    let lone_cr = text.matches('\r').count() - crlf;
    let lone_lf = text.matches('\n').count() - crlf;
    if [crlf, lone_cr, lone_lf]
        .into_iter()
        .filter(|count| *count > 0)
        .count()
        > 1
    {
        return Err(ErrorDto::validation("Mixed line endings; editing refused"));
    }
    let (normalized, newline) = if crlf > 0 {
        (text.replace("\r\n", "\n"), "CRLF")
    } else if lone_cr > 0 {
        (text.replace('\r', "\n"), "CR")
    } else {
        (text.to_owned(), "LF")
    };
    Ok((normalized, newline, bom))
}

fn encode(text: &str, newline: &str, bom: bool) -> Result<Vec<u8>, ErrorDto> {
    if text.len() > LIMIT
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(ErrorDto::validation("Invalid editor text or size"));
    }
    let mut raw = Vec::new();
    if bom {
        raw.extend_from_slice(&[0xef, 0xbb, 0xbf]);
    }
    match newline {
        "CRLF" => raw.extend_from_slice(text.replace('\n', "\r\n").as_bytes()),
        "CR" => raw.extend_from_slice(text.replace('\n', "\r").as_bytes()),
        "LF" => raw.extend_from_slice(text.as_bytes()),
        _ => return Err(ErrorDto::validation("Unsupported line ending")),
    }
    if raw.len() > LIMIT {
        return Err(ErrorDto::validation("Encoded file exceeds 512 KiB"));
    }
    Ok(raw)
}

fn read_raw(sftp: &Sftp, path: &Path, start: Instant) -> Result<(Vec<u8>, FileStat), ErrorDto> {
    deadline(start)?;
    let before = sftp
        .lstat(path)
        .map_err(|_| error("sftp", "Cannot inspect remote file"))?;
    if !before.is_file() || before.size.is_none_or(|n| n > LIMIT as u64) {
        return Err(ErrorDto::validation(
            "Only regular files up to 512 KiB with known size are supported",
        ));
    }
    let mut file = sftp
        .open(path)
        .map_err(|_| error("sftp", "Cannot open remote file"))?;
    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        deadline(start)?;
        let count = file
            .read(&mut buffer)
            .map_err(|_| error("sftp", "Remote read failed"))?;
        if count == 0 {
            break;
        }
        if raw.len() + count > LIMIT {
            return Err(ErrorDto::validation("File exceeds editor limit"));
        }
        raw.extend_from_slice(&buffer[..count]);
    }
    file.close()
        .map_err(|_| error("sftp", "Remote read close failed"))?;
    let after = sftp
        .lstat(path)
        .map_err(|_| error("sftp", "Cannot recheck remote file"))?;
    if !same_stat(&before, &after) || after.size != Some(raw.len() as u64) {
        return Err(error("conflict", "Remote file changed during read"));
    }
    Ok((raw, after))
}

fn load(sftp: &Sftp, path: &str, start: Instant) -> Result<Loaded, ErrorDto> {
    let (raw, stat) = read_raw(sftp, Path::new(path), start)?;
    let (text, newline, bom) = decode(&raw)?;
    let document = Document {
        path: path.to_owned(),
        text,
        version: version(&raw, &stat),
        newline,
        bom,
        permissions: stat
            .perm
            .map(|p| format!("{:04o}", p & 0o7777))
            .unwrap_or_else(|| "unknown".into()),
    };
    Ok(Loaded {
        document,
        raw,
        stat,
    })
}

fn sibling(path: &str, suffix: &str) -> String {
    let (parent, _) = path.rsplit_once('/').expect("validated path");
    format!("{parent}/.netstudio-{}.{suffix}", uuid::Uuid::new_v4())
}

fn missing(sftp: &Sftp, path: &Path) -> Result<(), ErrorDto> {
    match sftp.lstat(path) {
        Err(e) if e.code() == ErrorCode::SFTP(2) => Ok(()),
        Ok(_) => Err(error("exists", "Destination already exists")),
        Err(_) => Err(error("sftp", "Cannot verify destination")),
    }
}

// Never truncate an existing file. Track the created name before writing so
// an uncertain failure can report the exact temporary/backup path to the UI.
fn write_private(
    sftp: &Sftp,
    path: &str,
    raw: &[u8],
    start: Instant,
    created: &mut bool,
) -> Result<FileStat, ErrorDto> {
    deadline(start)?;
    let mut file = sftp
        .open_mode(
            Path::new(path),
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUSIVE,
            0o600,
            OpenType::File,
        )
        .map_err(|_| error("sftp", "Cannot create exclusive private file"))?;
    *created = true;
    let stat = file
        .stat()
        .map_err(|_| error("sftp", "Cannot verify private file permissions"))?;
    if !stat.is_file() || stat.perm.is_none_or(|p| p & 0o077 != 0) {
        return Err(error("permissions", "Server did not create a private file"));
    }
    for chunk in raw.chunks(8192) {
        deadline(start)?;
        file.write_all(chunk)
            .map_err(|_| error("sftp", "Remote write failed"))?;
    }
    file.flush()
        .map_err(|_| error("sftp", "Remote flush failed"))?;
    file.close()
        .map_err(|_| error("sftp", "Remote close failed"))?;
    let (check, stat) = read_raw(sftp, Path::new(path), start)?;
    if check != raw {
        return Err(error("integrity", "Remote read-back content differs"));
    }
    Ok(stat)
}

#[tauri::command]
pub async fn sftp_editor_open(
    connection_id: String,
    path: String,
    state: State<'_, RemoteState>,
) -> Result<Document, ErrorDto> {
    file_path(&path)?;
    with_remote(
        state.inner().clone(),
        connection_id.clone(),
        move |connection| {
            let connection = connection
                .as_ref()
                .filter(|c| c.info.id == connection_id)
                .ok_or_else(|| error("disconnected", "SSH connection changed or disconnected"))?;
            Ok(load(&connection.sftp, &path, Instant::now())?.document)
        },
    )
    .await
}

#[tauri::command]
pub async fn sftp_editor_save(
    request: SaveRequest,
    state: State<'_, RemoteState>,
) -> Result<SaveReply, ErrorDto> {
    file_path(&request.path)?;
    if !request.confirmed || request.text.len() > LIMIT || request.version.len() != 64 {
        return Err(ErrorDto::validation(
            "Confirm save with a valid document version",
        ));
    }
    if let Some(path) = &request.destination {
        file_path(path)?;
        if path == &request.path {
            return Err(ErrorDto::validation("Save As requires a different path"));
        }
    } else if !request.metadata_warning_accepted {
        return Err(ErrorDto::validation(
            "Acknowledge metadata and replacement limitations",
        ));
    }
    with_remote(state.inner().clone(), request.connection_id.clone(), move |connection| {
        let connection = connection.as_ref().filter(|c| c.info.id == request.connection_id)
            .ok_or_else(|| error("disconnected", "SSH connection changed or disconnected"))?;
        let sftp = &connection.sftp;
        let start = Instant::now();
        let original = load(sftp, &request.path, start)?;
        if original.document.version != request.version {
            return Err(error("conflict", "File changed on server; reload or copy draft before retrying"));
        }
        let raw = encode(&request.text, original.document.newline, original.document.bom)?;
        let target = request.destination.as_deref().unwrap_or(&request.path);
        let replacing = request.destination.is_none();
        if replacing {
            // Refuse unknown identity or special permission bits. Do not chown.
            if original.stat.uid.is_none() || original.stat.gid.is_none()
                || original.stat.perm.is_none_or(|p| p & 0o7000 != 0)
            {
                return Err(error("permissions", "Cannot safely preserve owner/group/mode; use Save As"));
            }
        } else {
            missing(sftp, Path::new(target))?;
        }
        let temporary = sibling(target, "part");
        let backup = sibling(target, "bak");
        let mut temp_created = false;
        let mut backup_created = false;
        let mut published = false;
        let outcome = (|| {
            let temp_stat = write_private(sftp, &temporary, &raw, start, &mut temp_created)?;
            if replacing {
                if temp_stat.uid != original.stat.uid || temp_stat.gid != original.stat.gid {
                    return Err(error("permissions", "Owner/group would change; use Save As"));
                }
                write_private(sftp, &backup, &original.raw, start, &mut backup_created)?;
                deadline(start)?;
                sftp.setstat(Path::new(&temporary), FileStat {
                    size: None, uid: None, gid: None,
                    perm: original.stat.perm.map(|p| p & 0o777), atime: None, mtime: None,
                }).map_err(|_| error("permissions", "Cannot preserve file permissions"))?;
                let stat = sftp.lstat(Path::new(&temporary)).map_err(|_| error("permissions", "Cannot verify new permissions"))?;
                if stat.uid != original.stat.uid || stat.gid != original.stat.gid
                    || stat.perm != original.stat.perm || !stat.is_file() {
                    return Err(error("permissions", "Replacement metadata does not match"));
                }
            }
            // Optimistic conflict check immediately before publication, not a lock.
            let current = load(sftp, &request.path, start)?;
            if current.document.version != request.version {
                return Err(error("conflict", "File changed before publication; original not intentionally replaced"));
            }
            if !replacing { missing(sftp, Path::new(target))?; }
            deadline(start)?;
            let flags = if replacing { RenameFlags::OVERWRITE | RenameFlags::ATOMIC | RenameFlags::NATIVE } else { RenameFlags::empty() };
            sftp.rename(Path::new(&temporary), Path::new(target), Some(flags))
                .map_err(|_| error("publish", "Rename not confirmed; no delete/retry fallback; inspect server before retrying"))?;
            published = true;
            temp_created = false;
            let saved = load(sftp, target, start)?;
            if saved.raw != raw { return Err(error("integrity", "Published content differs; inspect file and backup")); }
            Ok(saved.document)
        })();
        match outcome {
            Ok(document) => Ok(SaveReply { state: "saved", document: Some(document), backup: backup_created.then_some(backup), temporary: None, message: None }),
            Err(e) => {
                // Keep a verified/possibly partial backup for manual recovery.
                // Never delete original or undo a potentially successful rename.
                if temp_created && e.code != "publish" && sftp.unlink(Path::new(&temporary)).is_ok() { temp_created = false; }
                Ok(SaveReply { state: if published || e.code == "publish" { "uncertain" } else { "failed" },
                    document: None, backup: backup_created.then_some(backup), temporary: temp_created.then_some(temporary), message: Some(e.message) })
            }
        }
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_roundtrip_preserves_bom_and_line_endings() {
        let raw = b"\xef\xbb\xbfabc\r\ndef\r\n";
        let (text, newline, bom) = decode(raw).unwrap();
        assert_eq!(text, "abc\ndef\n");
        assert_eq!(encode(&text, newline, bom).unwrap(), raw);
        assert!(decode(b"a\r\nb\n").is_err());
        assert!(decode(b"a\rb\n").is_err());
        assert!(decode(b"a\r\nb\r").is_err());
        let hl7 = b"MSH|^~\\&|SYNTHETIC\rPID|1\r";
        let (text, newline, bom) = decode(hl7).unwrap();
        assert_eq!(newline, "CR");
        assert_eq!(text, "MSH|^~\\&|SYNTHETIC\nPID|1\n");
        assert_eq!(encode(&text, newline, bom).unwrap(), hl7);
        assert!(decode(b"\x0bMSH|TEST\r\x1c\r").is_err());
        assert!(decode(b"a\0b").is_err());
        assert!(decode(&[0xff]).is_err());
        assert!(encode(&"x".repeat(LIMIT + 1), "LF", false).is_err());
    }

    #[test]
    fn version_binds_content_and_metadata() {
        let mut stat = FileStat {
            size: Some(3),
            uid: Some(1000),
            gid: Some(1000),
            perm: Some(0o100644),
            atime: Some(1),
            mtime: Some(2),
        };
        let first = version(b"abc", &stat);
        assert_ne!(first, version(b"abd", &stat));
        stat.atime = Some(3);
        assert_eq!(first, version(b"abc", &stat));
        stat.mtime = Some(4);
        assert_ne!(first, version(b"abc", &stat));
    }
}
