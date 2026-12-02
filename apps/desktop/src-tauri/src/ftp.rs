//! Explicit, bounded plain FTP client. No active mode, TLS or arbitrary commands.
use crate::local_files;
use base64::{engine::general_purpose::STANDARD, Engine};
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use std::{net::{IpAddr, SocketAddr}, sync::Mutex, time::Duration};
use tauri::State;
use tokio::{io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader}, net::TcpStream};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

const FILE_LIMIT: usize = 8 * 1024 * 1024;
const LIST_LIMIT: usize = 256 * 1024;
const REPLY_LIMIT: usize = 16 * 1024;
const ENTRY_LIMIT: usize = 1000;

fn fail(message: &'static str) -> ErrorDto {
    ErrorDto { code: "ftp_failed", message, retryable: true }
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
    Connect { host: IpAddr, port: u16, username: String, password: String, authorized: bool, cleartext: bool },
    List,
    Cwd { path: String },
    Download { path: String, destination: String },
    Upload { data: String },
    UploadLocal { source: String, #[serde(rename = "expectedSize")] expected_size: u64, #[serde(rename = "expectedModified")] expected_modified: u64 },
    Disconnect,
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
        Self { state, connected, directory: None, entries: Vec::new(), raw_listing: None,
            limited: false, transferred: None, unique_name: None }
    }
}

struct Control {
    io: BufReader<TcpStream>,
    peer: IpAddr,
}
struct Response { code: u16, text: String }

fn reply_code(line: &[u8]) -> Option<(u16, u8)> {
    if line.len() < 4 || !line[..3].iter().all(u8::is_ascii_digit) || !matches!(line[3], b' ' | b'-') { return None; }
    let n = (line[0]-b'0') as u16 * 100 + (line[1]-b'0') as u16 * 10 + (line[2]-b'0') as u16;
    (100..=599).contains(&n).then_some((n,line[3]))
}

impl Control {
    async fn line(&mut self, budget: &mut usize) -> Result<Vec<u8>, ErrorDto> {
        let mut out = Vec::new();
        loop {
            let available = self.io.fill_buf().await.map_err(|_| fail("FTP control read failed"))?;
            if available.is_empty() { return Err(fail("FTP control connection closed")); }
            let n = available.iter().position(|&b| b == b'\n').map_or(available.len(),|p|p+1);
            if n > *budget { return Err(fail("FTP reply exceeds limit")); }
            out.extend_from_slice(&available[..n]);
            *budget -= n;
            self.io.consume(n);
            if out.last() == Some(&b'\n') {
                if !out.ends_with(b"\r\n") { return Err(fail("Malformed FTP line ending")); }
                out.truncate(out.len()-2);
                return Ok(out);
            }
        }
    }
    async fn response(&mut self) -> Result<Response, ErrorDto> {
        let mut budget = REPLY_LIMIT;
        let first = self.line(&mut budget).await?;
        let (code, marker) = reply_code(&first).ok_or_else(||fail("Malformed FTP reply"))?;
        let last = if marker == b'-' {
            loop {
                let line = self.line(&mut budget).await?;
                if reply_code(&line) == Some((code,b' ')) { break line; }
            }
        } else { first };
        // Never expose raw control messages (server may echo credentials).
        Ok(Response { code, text: String::from_utf8_lossy(&last[4..]).into_owned() })
    }
    async fn command(&mut self, command: &str, argument: Option<&str>) -> Result<Response, ErrorDto> {
        let mut line = Zeroizing::new(command.to_owned());
        if let Some(value) = argument {
            if !(safe(value, 2048) || command == "PASS" && value.is_empty()) { return Err(ErrorDto::validation("Invalid FTP argument")); }
            line.push(' ');
            line.push_str(value);
        }
        line.push_str("\r\n");
        self.io.get_mut().write_all(line.as_bytes()).await.map_err(|_|fail("FTP command write failed"))?;
        self.response().await
    }
    async fn require(&mut self, cmd: &str, arg: Option<&str>, codes: &[u16]) -> Result<Response, ErrorDto> {
        let response = self.command(cmd,arg).await?;
        if codes.contains(&response.code) { Ok(response) } else { Err(fail("FTP server refused the operation")) }
    }
    async fn passive(&mut self) -> Result<TcpStream, ErrorDto> {
        let r = self.command("EPSV",None).await?;
        let port = if r.code == 229 {
            epsv(&r.text)
        } else if self.peer.is_ipv4() && matches!(r.code,500|501|502|504|522) {
            let r = self.require("PASV",None,&[227]).await?;
            pasv(&r.text)
        } else { None }.filter(|&p| p >= 1024).ok_or_else(||fail("Unsupported or unsafe FTP passive response"))?;
        // Ignore the server-provided PASV host: only the authorized control peer.
        TcpStream::connect(SocketAddr::new(self.peer,port)).await.map_err(|_|fail("FTP data connection failed"))
    }
    async fn receive(&mut self, cmd: &str, arg: Option<&str>, limit: usize) -> Result<Option<Vec<u8>>, ErrorDto> {
        let data = self.passive().await?;
        let r = self.command(cmd,arg).await?;
        if cmd == "MLSD" && matches!(r.code,500|501|502|504) { return Ok(None); }
        if !matches!(r.code,125|150) { return Err(fail("FTP data transfer refused")); }
        let mut out = Vec::new();
        data.take(limit as u64 + 1).read_to_end(&mut out).await.map_err(|_|fail("FTP data read failed"))?;
        if out.len() > limit { return Err(ErrorDto { code:"output_limit",message:"FTP transfer exceeds size limit",retryable:false }); }
        if !matches!(self.response().await?.code,226|250) { return Err(fail("FTP transfer completion not confirmed")); }
        Ok(Some(out))
    }
    async fn upload_unique(&mut self, bytes: &[u8]) -> Result<Reply, ErrorDto> {
        if bytes.len() > FILE_LIMIT { return Err(ErrorDto::validation("FTP upload exceeds 8 MiB")); }
        let mut socket = self.passive().await?;
        // STOU only: no STOR fallback or overwrite.
        let r = self.require("STOU", None, &[125,150]).await?;
        let name = r.text.strip_prefix("FILE: ").filter(|v| safe(v,2048)).map(str::to_owned);
        socket.write_all(bytes).await.map_err(|_|fail("FTP upload interrupted; server may retain a partial file"))?;
        socket.shutdown().await.map_err(|_|fail("FTP upload completion uncertain"))?;
        drop(socket);
        if !matches!(self.response().await?.code,226|250) { return Err(fail("FTP upload completion uncertain")); }
        let mut reply = Reply::new("completed",true);
        reply.transferred = Some(bytes.len());
        reply.unique_name = name;
        Ok(reply)
    }
    async fn listing(&mut self) -> Result<Reply, ErrorDto> {
        let mut reply = Reply::new("completed",true);
        let pwd = self.require("PWD",None,&[257]).await?;
        reply.directory = quoted_path(&pwd.text);
        if let Some(bytes) = self.receive("MLSD",None,LIST_LIMIT).await? {
            let (entries, limited) = mlsd(&bytes)?;
            reply.entries = entries;
            reply.limited = limited;
        } else {
            let bytes = self.receive("LIST",None,LIST_LIMIT).await?.ok_or_else(||fail("FTP listing unavailable"))?;
            // LIST format is server-specific. Never guess file type/path from it.
            reply.raw_listing = Some(String::from_utf8_lossy(&bytes).chars().filter(|c| !c.is_control() || matches!(c,'\r'|'\n'|'\t')).collect());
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
    if b.len() < 5 || b[0] != b[1] || b[0] != b[2] || b[0] != *b.last()? || b[0].is_ascii_digit() { return None; }
    std::str::from_utf8(&b[3..b.len()-1]).ok()?.parse().ok()
}
fn pasv(text: &str) -> Option<u16> {
    let numbers: Vec<u8> = parentheses(text)?.split(',').map(|v|v.trim().parse::<u8>()).collect::<Result<_,_>>().ok()?;
    if numbers.len()!=6 {return None;}
    Some(u16::from(numbers[4])*256+u16::from(numbers[5]))
}
fn quoted_path(text: &str) -> Option<String> {
    let mut chars = text.strip_prefix('"')?.chars().peekable();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if chars.peek() == Some(&'"') { chars.next(); result.push('"'); }
            else { return safe(&result,2048).then_some(result); }
        } else { result.push(ch); }
    }
    None
}
fn mlsd(bytes: &[u8]) -> Result<(Vec<Entry>,bool),ErrorDto> {
    let text = std::str::from_utf8(bytes).map_err(|_|fail("FTP listing is not UTF-8"))?;
    let mut rows = Vec::new();
    let mut limited = false;
    for line in text.lines().filter(|s|!s.is_empty()) {
        if rows.len() == ENTRY_LIMIT { limited = true; break; }
        let Some((facts,name)) = line.split_once(' ') else { limited=true; continue; };
        if !safe(name,2048) || name.starts_with('-') || name.contains('/') || name.contains('\\') || matches!(name,"."|"..") { limited=true; continue; }
        let mut kind = "other";
        let mut size = None;
        for fact in facts.split(';') {
            if let Some((k,v)) = fact.split_once('=') {
                if k.eq_ignore_ascii_case("type") {
                    kind = match v.to_ascii_lowercase().as_str() { "file"=>"file","dir"=>"directory","cdir"|"pdir"=>"skip",_=>"other" };
                } else if k.eq_ignore_ascii_case("size") {
                    size = v.parse::<u64>().ok().filter(|&v|v<=9_007_199_254_740_991);
                }
            }
        }
        if kind != "skip" { rows.push(Entry { name:name.to_owned(),kind,size }); }
    }
    Ok((rows,limited))
}

async fn login(host: IpAddr, port: u16, username: String, password: Zeroizing<String>, authorized: bool, cleartext: bool) -> Result<Control,ErrorDto> {
    if !authorized || !cleartext || port==0 || host.is_unspecified() || host.is_multicast()
        || matches!(host,IpAddr::V4(v) if v.is_broadcast())
        || !safe(&username,256) || password.len()>1024 || password.chars().any(char::is_control) {
        return Err(ErrorDto::validation("Explicit authorized IP, port, credentials and plain FTP consent required"));
    }
    let socket = TcpStream::connect(SocketAddr::new(host,port)).await.map_err(|_|fail("FTP connection failed"))?;
    let mut control = Control { io: BufReader::new(socket),peer:host };
    let greeting=control.response().await?;
    if greeting.code==120 {
        if control.response().await?.code!=220 { return Err(fail("FTP greeting refused")); }
    } else if greeting.code!=220 { return Err(fail("FTP greeting refused")); }
    let user=control.command("USER",Some(&username)).await?;
    if user.code==331 {
        control.require("PASS",Some(password.as_str()),&[230]).await?;
    } else if user.code!=230 { return Err(fail("FTP authentication refused")); }
    drop(password);
    control.require("TYPE",Some("I"),&[200]).await?;
    Ok(control)
}

fn read_selected_local(source: &str, size: u64, modified: u64) -> Result<Vec<u8>,ErrorDto> {
    use std::{fs, io::Read};
    if size > FILE_LIMIT as u64 { return Err(ErrorDto::validation("FTP upload exceeds 8 MiB")); }
    let path = local_files::checked_path(source)?;
    let matches = |meta: &fs::Metadata| meta.is_file() && !local_files::is_link(meta)
        && meta.len() == size && local_files::modified_ms(meta) == Some(modified);
    if !matches(&local_files::existing(&path)?) { return Err(fail("Local selection changed; refresh directory")); }
    let file = fs::File::open(&path).map_err(|_|fail("Cannot open selected local file"))?;
    if !matches(&file.metadata().map_err(|_|fail("Cannot inspect selected local file"))?) {
        return Err(fail("Local selection changed; refresh directory"));
    }
    let mut bytes = Vec::new();
    (&file).take(FILE_LIMIT as u64 + 1).read_to_end(&mut bytes).map_err(|_|fail("Cannot read selected local file"))?;
    if bytes.len() as u64 != size || !matches(&file.metadata().map_err(|_|fail("Cannot inspect selected local file"))?)
        || !matches(&local_files::existing(&path)?) {
        return Err(fail("Local file changed during read; refresh directory"));
    }
    Ok(bytes)
}

fn save_download(destination: &str, bytes: &[u8]) -> Result<(),ErrorDto> {
    use std::{fs,io::Write};
    let path=local_files::checked_path(destination)?;
    let parent=path.parent().ok_or_else(||ErrorDto::validation("Select a local destination file"))?;
    if path.file_name().is_none() || !local_files::existing(parent)?.is_dir() {return Err(ErrorDto::validation("Select an existing local destination directory"));}
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
        _=>return Err(fail("Local destination exists or cannot be verified")),
    }
    let staged=parent.join(format!(".netstudio-ftp-{}.part",uuid::Uuid::new_v4()));
    let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&staged).map_err(|_|fail("Cannot create download staging file"))?;
    let result=file.write_all(bytes).and_then(|_|file.sync_all());
    drop(file);
    let result=result.and_then(|_|local_files::move_no_replace(&staged,&path));
    if result.is_err(){
        if fs::remove_file(&staged).is_err(){return Err(fail("Download failed; staging cleanup not confirmed"));}
        return Err(fail("Cannot publish download without overwrite"));
    }
    Ok(())
}

#[derive(Default)]
pub struct FtpState {
    session: tokio::sync::Mutex<Option<Control>>,
    active: Mutex<Option<CancellationToken>>,
}
struct Active<'a>(&'a Mutex<Option<CancellationToken>>);
impl Drop for Active<'_> {
    fn drop(&mut self){if let Ok(mut slot)=self.0.lock(){*slot=None;}}
}

async fn execute(slot: &mut Option<Control>, request: Request) -> Result<Reply,ErrorDto> {
    match request {
        Request::Connect {host,port,username,password,authorized,cleartext} => {
            let password=Zeroizing::new(password);
            if slot.is_some(){return Err(fail("Disconnect the current FTP session first"));}
            let mut control=login(host,port,username,password,authorized,cleartext).await?;
            let reply=control.listing().await?;
            *slot=Some(control);
            Ok(reply)
        }
        Request::Disconnect=>{
            // Closing the owned socket cannot affect another session.
            *slot=None;
            Ok(Reply::new("closed",false))
        }
        request=>{
            let control=slot.as_mut().ok_or_else(||fail("Connect to FTP first"))?;
            match request {
                Request::List=>control.listing().await,
                Request::Cwd{path}=>{
                    remote_path(&path)?;
                    control.require("CWD",Some(&path),&[250]).await?;
                    control.listing().await
                }
                Request::Download{path,destination}=>{
                    remote_path(&path)?;
                    // Validate destination before contacting server.
                    let target=local_files::checked_path(&destination)?;
                    let parent=target.parent().ok_or_else(||ErrorDto::validation("Local destination required"))?;
                    if !local_files::existing(parent)?.is_dir() || target.file_name().is_none(){return Err(ErrorDto::validation("Invalid local destination"));}
                    match std::fs::symlink_metadata(&target){
                        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
                        _=>return Err(fail("Local destination exists or cannot be verified")),
                    }
                    let data=control.receive("RETR",Some(&path),FILE_LIMIT).await?.ok_or_else(||fail("FTP download failed"))?;
                    let n=data.len();
                    // Bounded synchronous publication after the network phase;
                    // no await/cancellation between staging creation and cleanup.
                    save_download(&destination,&data)?;
                    let mut reply=Reply::new("completed",true);reply.transferred=Some(n);Ok(reply)
                }
                Request::Upload{data}=>{
                    if data.len()>FILE_LIMIT.div_ceil(3)*4{return Err(ErrorDto::validation("FTP upload exceeds 8 MiB"));}
                    let bytes=STANDARD.decode(data).map_err(|_|ErrorDto::validation("Invalid FTP upload encoding"))?;
                    if bytes.len()>FILE_LIMIT{return Err(ErrorDto::validation("FTP upload exceeds 8 MiB"));}
                    control.upload_unique(&bytes).await
                }
                Request::UploadLocal { source, expected_size, expected_modified } => {
                    let bytes = tokio::task::spawn_blocking(move || read_selected_local(&source, expected_size, expected_modified))
                        .await.map_err(|_|fail("Local file reader failed"))??;
                    control.upload_unique(&bytes).await
                }
                _=>Err(ErrorDto::validation("Invalid FTP operation")),
            }
        }
    }
}

#[tauri::command]
pub async fn ftp_action(request: Request,state:State<'_,FtpState>)->Result<Reply,ErrorDto>{
    run_action(state,async {Ok(request)}).await
}

pub(crate) async fn run_action(state:State<'_,FtpState>,request:impl std::future::Future<Output=Result<Request,ErrorDto>>+Send)->Result<Reply,ErrorDto>{
    let mut session=state.session.try_lock().map_err(|_|ErrorDto{code:"conflict",message:"FTP operation already running",retryable:true})?;
    let token=CancellationToken::new();
    {
        let mut active=state.active.lock().map_err(|_|fail("FTP cancellation state unavailable"))?;
        *active=Some(token.clone());
    }
    let _active=Active(&state.active);
    let outcome=tokio::select!{
        biased;
        _=token.cancelled()=>Err(ErrorDto{code:"cancelled",message:"FTP operation cancelled; transfer outcome may be uncertain",retryable:true}),
        r=tokio::time::timeout(Duration::from_secs(60),async {let request=request.await?;execute(&mut session,request).await})=>match r{
            Ok(result)=>result,
            Err(_)=>Err(ErrorDto{code:"timeout",message:"FTP operation timed out; transfer outcome may be uncertain",retryable:true})
        }
    };
    // Any error can desynchronize the protocol; fail closed and reconnect.
    if outcome.is_err(){*session=None;}
    outcome
}
#[tauri::command]
pub fn ftp_cancel(state:State<'_,FtpState>)->Result<(),ErrorDto>{
    if let Some(token)=state.active.lock().map_err(|_|fail("FTP cancellation state unavailable"))?.as_ref(){token.cancel();}
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn passive_and_quoted_replies(){
        assert_eq!(epsv("Entering Extended Passive Mode (|||50123|)"),Some(50123));
        assert_eq!(pasv("Entering Passive Mode (203,0,113,2,195,203)"),Some(50123));
        assert_eq!(epsv("(|||99999|)"),None);
        assert_eq!(pasv("(1,2,3,4,256,1)"),None);
        assert_eq!(quoted_path("\"/some \"\"path\"\"\" is current").as_deref(),Some("/some \"path\""));
        assert_eq!(reply_code(b"220-Welcome"),Some((220,b'-')));
        assert!(reply_code(b"220x").is_none());
    }
    #[tokio::test]
    async fn loopback_passive_listing_ignores_advertised_host() {
        use tokio::net::TcpListener;
        let server=TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data=TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port=server.local_addr().unwrap().port();
        let data_port=data.local_addr().unwrap().port();
        let server_task=tokio::spawn(async move {
            let (stream,_)=server.accept().await.unwrap();
            let mut io=BufReader::new(stream);
            io.get_mut().write_all(b"220-Welcome\r\n220 Ready\r\n").await.unwrap();
            for (expected,response) in [
                ("USER test\r\n","331 Password required\r\n"),
                ("PASS synthetic\r\n","230 Login successful\r\n"),
                ("TYPE I\r\n","200 Binary\r\n"),
                ("PWD\r\n","257 \"/\" current\r\n"),
                ("EPSV\r\n","500 Unsupported\r\n"),
            ] {
                let mut line=String::new();
                io.read_line(&mut line).await.unwrap();
                assert_eq!(line,expected);
                io.get_mut().write_all(response.as_bytes()).await.unwrap();
            }
            let mut line=String::new();
            io.read_line(&mut line).await.unwrap();
            assert_eq!(line,"PASV\r\n");
            // TEST-NET address is not dialed: actual peer is loopback.
            let r=format!("227 Entering Passive Mode (192,0,2,99,{},{})\r\n",data_port/256,data_port%256);
            io.get_mut().write_all(r.as_bytes()).await.unwrap();
            let (mut socket,_)=data.accept().await.unwrap();
            line.clear();io.read_line(&mut line).await.unwrap();
            assert_eq!(line,"MLSD\r\n");
            io.get_mut().write_all(b"150 Transfer\r\n").await.unwrap();
            socket.write_all(b"type=file;size=3; test.txt\r\n").await.unwrap();
            socket.shutdown().await.unwrap();
            drop(socket);
            io.get_mut().write_all(b"226 Done\r\n").await.unwrap();
        });
        let client=async {
            let mut control=login("127.0.0.1".parse().unwrap(),port,"test".into(),Zeroizing::new("synthetic".into()),true,true).await.unwrap();
            let result=control.listing().await.unwrap();
            assert_eq!(result.entries[0].name,"test.txt");
            assert_eq!(result.entries[0].size,Some(3));
            server_task.await.unwrap();
        };
        tokio::time::timeout(Duration::from_secs(5),client).await.unwrap();
    }
    #[cfg(windows)]
    #[test]
    fn selected_local_upload_is_bounded_and_revalidated() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("netstudio-ftp-fixture-{}",uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("sample.txt");
        fs::write(&path,b"abc").unwrap();
        let raw=path.to_str().unwrap();
        let modified=local_files::modified_ms(&fs::metadata(&path).unwrap()).unwrap();
        assert_eq!(read_selected_local(raw,3,modified).unwrap(),b"abc");
        assert!(read_selected_local(raw,4,modified).is_err());
        assert!(read_selected_local(raw,FILE_LIMIT as u64+1,modified).is_err());
        assert!(read_selected_local(raw,3,modified.wrapping_add(1)).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn listing_and_injection(){
        let (rows,limited)=mlsd(b"type=cdir; .\r\ntype=dir; folder\r\ntype=file;size=42; file name.txt\r\ntype=file; ../bad\r\n").unwrap();
        assert_eq!(rows.len(),2);assert_eq!(rows[1].size,Some(42));assert!(limited);
        assert!(remote_path("x\r\nDELE x").is_err());
        assert!(remote_path("-option").is_err());
    }
}
