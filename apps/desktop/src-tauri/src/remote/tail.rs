use super::search::{absolute, pattern};
use super::{error, with_remote, RemoteState};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ssh2::Sftp;
use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use tauri::State;

const CHUNK: u64 = 64 * 1024;
const ANCHOR: u64 = 128;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    connection_id: String,
    path: String,
    cursor: Option<Cursor>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cursor {
    offset: u64,
    anchor: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    cursor: Cursor,
    bytes: Vec<u8>,
    size: u64,
    reset: bool,
    skipped_bytes: u64,
    more: bool,
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn read_at(file: &mut ssh2::File, offset: u64, count: u64) -> Result<Vec<u8>, ErrorDto> {
    file.seek(SeekFrom::Start(offset))
        .map_err(|_| error("sftp", "Cannot seek in log file"))?;
    let mut bytes = vec![0; count as usize];
    file.read_exact(&mut bytes)
        .map_err(|_| error("sftp", "Log changed or read failed; retry or restart"))?;
    Ok(bytes)
}

fn anchor(file: &mut ssh2::File, offset: u64) -> Result<String, ErrorDto> {
    let size = offset.min(ANCHOR);
    Ok(hash(&read_at(file, offset - size, size)?))
}

fn read_chunk(sftp: &Sftp, request: &Request) -> Result<Reply, ErrorDto> {
    let path = Path::new(&request.path);
    let stat = sftp
        .lstat(path)
        .map_err(|_| error("sftp", "Cannot inspect log file"))?;
    if !stat.is_file() {
        return Err(ErrorDto::validation(
            "Log viewer requires a regular file, not a symlink",
        ));
    }
    let mut file = sftp
        .open(path)
        .map_err(|_| error("sftp", "Cannot open log file"))?;
    let stat = file
        .stat()
        .map_err(|_| error("sftp", "Cannot inspect open log"))?;
    if !stat.is_file() {
        return Err(ErrorDto::validation("Log is not a regular file"));
    }
    let size = stat
        .size
        .ok_or_else(|| error("sftp", "Log size unavailable"))?;
    // Reopen on every poll, compare trailing content anchor with prior offset.
    // SFTP v3 exposes no stable inode identity; same-content rotations can evade detection.
    let mut reset = false;
    let offset = match &request.cursor {
        Some(cursor)
            if cursor.offset <= size && anchor(&mut file, cursor.offset)? == cursor.anchor =>
        {
            cursor.offset
        }
        Some(_) => {
            reset = true;
            size.saturating_sub(CHUNK)
        }
        None => size.saturating_sub(CHUNK),
    };
    let skipped_bytes = if request.cursor.is_none() || reset {
        offset
    } else {
        0
    };
    let count = (size - offset).min(CHUNK);
    let bytes = read_at(&mut file, offset, count)?;
    let next = offset + bytes.len() as u64;
    let cursor = Cursor {
        offset: next,
        anchor: anchor(&mut file, next)?,
    };
    Ok(Reply {
        cursor,
        bytes,
        size,
        reset,
        skipped_bytes,
        more: next < size,
    })
}

#[tauri::command]
pub async fn remote_tail_read(
    request: Request,
    state: State<'_, RemoteState>,
) -> Result<Reply, ErrorDto> {
    absolute(&request.path)?;
    if request
        .cursor
        .as_ref()
        .is_some_and(|c| c.anchor.len() != 64 || !c.anchor.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(ErrorDto::validation("Invalid log cursor"));
    }
    with_remote(
        state.inner().clone(),
        request.connection_id.clone(),
        move |connection| {
            let connection = connection
                .as_ref()
                .filter(|c| c.info.id == request.connection_id)
                .ok_or_else(|| error("disconnected", "SSH connection changed or disconnected"))?;
            read_chunk(&connection.sftp, &request)
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FilterRequest {
    lines: Vec<String>,
    query: String,
    regex: bool,
    case_sensitive: bool,
}

#[tauri::command]
pub async fn remote_log_filter(request: FilterRequest) -> Result<Vec<usize>, ErrorDto> {
    if request.lines.len() > 2000
        || request.lines.iter().map(String::len).sum::<usize>() > 1024 * 1024
    {
        return Err(ErrorDto::validation("Log filter input exceeds limit"));
    }
    tokio::task::spawn_blocking(move || {
        if request.query.is_empty() {
            return Ok((0..request.lines.len()).collect());
        }
        let matcher = pattern(&request.query, request.regex, request.case_sensitive)?;
        Ok(request
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, s)| matcher.is_match(s).then_some(i))
            .collect())
    })
    .await
    .map_err(|_| error("internal", "Log filter worker failed"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchor_hash_changes_with_content() {
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_ne!(hash(b"abc"), hash(b"abd"));
    }
}
