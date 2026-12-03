//! Passive ARP and DHCP observation on a single explicitly selected Ethernet adapter.
//! No packet transmission, promiscuous mode, payload persistence or DLL bundling.
use serde::Serialize;
use std::net::Ipv4Addr;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

mod dhcp;
pub use dhcp::DhcpEvidence;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub ip: Ipv4Addr,
    pub mac: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub observations: Vec<Observation>,
    pub dhcp: Vec<DhcpEvidence>,
    pub frames: usize,
    pub state: &'static str,
}
fn arp_sender(frame: &[u8]) -> Option<Observation> {
    let mut offset = 14;
    let mut protocol = u16::from_be_bytes(frame.get(12..14)?.try_into().ok()?);
    if matches!(protocol, 0x8100 | 0x88a8) {
        protocol = u16::from_be_bytes(frame.get(16..18)?.try_into().ok()?);
        offset += 4;
    }
    if protocol != 0x0806 {
        return None;
    }
    let arp = frame.get(offset..offset + 28)?;
    if arp[..6] != [0, 1, 8, 0, 6, 4] || !matches!(arp[6..8], [0, 1] | [0, 2]) {
        return None;
    }
    let mac = &arp[8..14];
    if mac != frame.get(6..12)? || mac[0] & 1 != 0 || mac.iter().all(|b| *b == 0) {
        return None;
    }
    let ip = Ipv4Addr::new(arp[14], arp[15], arp[16], arp[17]);
    if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() || ip.is_loopback() {
        return None;
    }
    Some(Observation {
        ip,
        mac: mac.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":"),
    })
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ffi::{CString, OsString, c_char, c_int, c_void},
        os::windows::ffi::{OsStrExt, OsStringExt},
        path::PathBuf,
        ptr,
        time::{Duration, Instant},
    };
    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
        fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
        fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: Handle) -> c_int;
    }
    struct Library(Handle);
    impl Drop for Library {
        fn drop(&mut self) {
            // SAFETY: owned module handle, all captures have closed first.
            unsafe { FreeLibrary(self.0); }
        }
    }
    impl Library {
        fn open() -> Result<Self, &'static str> {
            let mut buffer = [0u16; 32768];
            // SAFETY: writable buffer with declared capacity.
            let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
            if len == 0 || len >= buffer.len() {
                return Err("system_directory");
            }
            let path = PathBuf::from(OsString::from_wide(&buffer[..len]))
                .join("Npcap").join("wpcap.dll");
            if !path.is_file() {
                return Err("not_installed");
            }
            let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: exact absolute system path; dependencies only from DLL
            // directory or System32, never cwd/PATH. No WinPcap fallback.
            let module = unsafe { LoadLibraryExW(name.as_ptr(), ptr::null_mut(), 0x100 | 0x800) };
            if module.is_null() { Err("load_failed") } else { Ok(Self(module)) }
        }
        fn symbol(&self, name: &CStrLiteral) -> Result<*mut c_void, &'static str> {
            // SAFETY: static NUL-terminated exported symbol name.
            let address = unsafe { GetProcAddress(self.0, name.0.as_ptr()) };
            if address.is_null() { Err("api_missing") } else { Ok(address) }
        }
    }
    struct CStrLiteral(&'static [u8]);
    macro_rules! symbol {
        ($lib:expr, $name:literal, $ty:ty) => {{
            let raw = $lib.symbol(&CStrLiteral(concat!($name, "\0").as_bytes()))?;
            // SAFETY: libpcap C ABI, exact documented export/signature.
            unsafe { std::mem::transmute::<*mut c_void, $ty>(raw) }
        }};
    }
    type Close = unsafe extern "C" fn(Handle);
    struct Capture(Handle, Close);
    impl Drop for Capture {
        fn drop(&mut self) {
            // SAFETY: owned live capture, library remains loaded.
            unsafe { (self.1)(self.0); }
        }
    }
    #[repr(C)]
    struct BpfProgram {
        len: u32,
        instructions: *mut c_void,
    }
    #[repr(C)]
    struct Header {
        seconds: i32,
        micros: i32,
        captured: u32,
        original: u32,
    }
    pub fn status() -> &'static str {
        match Library::open() {
            Ok(_) => "library_loaded",
            Err(e) => e,
        }
    }
    pub fn observe(guid: Uuid, cancel: &CancellationToken) -> Result<Report, &'static str> {
        if guid.is_nil() || cancel.is_cancelled() {
            return Err("cancelled");
        }
        let library = Library::open()?;
        let open = symbol!(library, "pcap_open_live", unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *mut c_char) -> Handle);
        let close = symbol!(library, "pcap_close", Close);
        let datalink = symbol!(library, "pcap_datalink", unsafe extern "C" fn(Handle) -> c_int);
        let compile = symbol!(library, "pcap_compile", unsafe extern "C" fn(Handle, *mut BpfProgram, *const c_char, c_int, u32) -> c_int);
        let setfilter = symbol!(library, "pcap_setfilter", unsafe extern "C" fn(Handle, *mut BpfProgram) -> c_int);
        let freecode = symbol!(library, "pcap_freecode", unsafe extern "C" fn(*mut BpfProgram));
        let nonblock = symbol!(library, "pcap_setnonblock", unsafe extern "C" fn(Handle, c_int, *mut c_char) -> c_int);
        let next = symbol!(library, "pcap_next_ex", unsafe extern "C" fn(Handle, *mut *mut Header, *mut *const u8) -> c_int);
        let name = CString::new(format!(r"\Device\NPF_{}", guid.braced())).map_err(|_| "adapter_invalid")?;
        let mut error = [0 as c_char; 256];
        // SAFETY: fixed canonical adapter GUID, 2048-byte snaplen, no
        // promiscuous mode, bounded read timeout, standard error buffer.
        let handle = unsafe { open(name.as_ptr(), 2048, 0, 100, error.as_mut_ptr()) };
        if handle.is_null() {
            return Err("open_failed");
        }
        let capture = Capture(handle, close);
        if unsafe { datalink(capture.0) } != 1 {
            return Err("unsupported_link");
        }
        let mut program = BpfProgram { len: 0, instructions: ptr::null_mut() };
        if unsafe { compile(capture.0, &mut program, c"(arp or (ip and udp and src port 67 and dst port 68)) or (vlan and (arp or (ip and udp and src port 67 and dst port 68)))".as_ptr(), 1, u32::MAX) } != 0 {
            return Err("filter_failed");
        }
        let applied = unsafe { setfilter(capture.0, &mut program) };
        unsafe { freecode(&mut program); }
        if applied != 0 || unsafe { nonblock(capture.0, 1, error.as_mut_ptr()) } != 0 {
            return Err("filter_failed");
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut observations = Vec::new();
        let mut dhcp = Vec::new();
        let mut frames = 0;
        while Instant::now() < deadline && frames < 20_000 && observations.len() < 256 && dhcp.len() < 64 && !cancel.is_cancelled() {
            let mut header = ptr::null_mut();
            let mut data = ptr::null();
            // SAFETY: output pointers valid for call; returned packet is
            // inspected immediately, never held across next or close.
            match unsafe { next(capture.0, &mut header, &mut data) } {
                0 => std::thread::sleep(Duration::from_millis(25)),
                1 if !header.is_null() && !data.is_null() => {
                    frames += 1;
                    let len = unsafe { (*header).captured } as usize;
                    if !(14..=2048).contains(&len) { continue; }
                    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
                    if let Some(row) = arp_sender(bytes) {
                        if !observations.contains(&row) { observations.push(row); }
                    } else if let Some(row) = dhcp::parse(bytes) {
                        if !dhcp.contains(&row) { dhcp.push(row); }
                    }
                }
                _ => return Err("read_failed"),
            }
        }
        let state = if cancel.is_cancelled() { "cancelled" } else if frames >= 20_000 || observations.len() >= 256 || dhcp.len() >= 64 { "limited" } else { "completed" };
        Ok(Report { observations, dhcp, frames, state })
    }
}
pub fn status() -> &'static str {
    #[cfg(windows)]
    { windows::status() }
    #[cfg(not(windows))]
    { "unsupported" }
}
pub fn observe(guid: Uuid, cancel: &CancellationToken) -> Result<Report, &'static str> {
    #[cfg(windows)]
    { windows::observe(guid, cancel) }
    #[cfg(not(windows))]
    { let _ = (guid, cancel); Err("unsupported") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arp_sender_is_not_target_or_mask() {
        let mut frame = [0u8; 42];
        frame[6..12].copy_from_slice(&[2, 1, 2, 3, 4, 5]);
        frame[12..14].copy_from_slice(&[8, 6]);
        frame[14..22].copy_from_slice(&[0, 1, 8, 0, 6, 4, 0, 1]);
        frame[22..28].copy_from_slice(&[2, 1, 2, 3, 4, 5]);
        frame[28..32].copy_from_slice(&[192, 168, 77, 4]);
        frame[38..42].copy_from_slice(&[192, 168, 77, 9]);
        assert_eq!(arp_sender(&frame).unwrap().ip, Ipv4Addr::new(192, 168, 77, 4));
        assert!(arp_sender(&frame[..40]).is_none());
        frame[28..32].fill(0);
        assert!(arp_sender(&frame).is_none());
    }
}
