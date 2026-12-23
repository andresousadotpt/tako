use std::ffi::{OsString, c_int, c_void};
use std::io;
use std::mem;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::str::FromStr;

use core_foundation::base::{CFType, TCFType};
use core_foundation::data::CFData;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use security_framework::os::macos::code_signing::{
    Flags, GuestAttributes, SecCode, SecRequirement,
};

use super::SocketEnd;

const PATH_BYTES: usize = 4 * 1024;
const STANDARD_STREAMS: std::ops::RangeInclusive<i32> = 0..=2;
const PROC_PIDFDSOCKETINFO: c_int = 3;
const SOCKET_FDINFO_WORDS: usize = 792 / 8;
const PFI_FI_STATUS_WORD: usize = 0;
const PFI_FI_STATUS_SHIFT: u32 = 32;
const PSI_SOI_SO_WORD: usize = 160 / 8;
const PSI_PRI_UN_UNSI_CONN_SO_WORD: usize = 264 / 8;
const PROC_FP_SHARED: u32 = 1;
const PROC_FP_CLEXEC: u32 = 1 << 1;
const SPARE_FILES: usize = 32;
const LIVE_STATUS: u32 = 1 << 3;
const HARDENED_RUNTIME: i64 = 0x1_0000;
const DEBUGGED: i64 = 0x1000_0000;
const NO_WAY_IN_FOR_OTHER_CODE: &str = r#"!entitlement["com.apple.security.get-task-allow"] exists and !entitlement["com.apple.security.cs.allow-dyld-environment-variables"] exists and !entitlement["com.apple.security.cs.disable-library-validation"] exists"#;

type SocketFdinfo = [u64; SOCKET_FDINFO_WORDS];

unsafe extern "C" {
    fn proc_pidpath_audittoken(token: *mut [u32; 8], buffer: *mut c_void, bytes: u32) -> c_int;
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecCodeInfoStatus: CFStringRef;

    fn SecCodeCopySigningInformation(
        code: *const c_void,
        flags: u32,
        information: *mut CFDictionaryRef,
    ) -> i32;
}

pub fn read_token(socket: BorrowedFd<'_>) -> io::Result<[u32; 8]> {
    let mut token = [0_u32; 8];
    let expected = mem::size_of_val(&token) as libc::socklen_t;
    let mut size = expected;
    let code = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERTOKEN,
            token.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if code != 0 {
        return Err(io::Error::last_os_error());
    }
    if size != expected {
        return Err(invalid("macOS gave half an audit token"));
    }
    Ok(token)
}

pub fn program(token: &[u32; 8]) -> io::Result<PathBuf> {
    let mut token = *token;
    let mut path = vec![0_u8; PATH_BYTES];
    let length = unsafe {
        proc_pidpath_audittoken(&raw mut token, path.as_mut_ptr().cast(), PATH_BYTES as u32)
    };
    let length = usize::try_from(length)
        .ok()
        .filter(|length| *length > 0)
        .ok_or_else(io::Error::last_os_error)?;
    path.truncate(length);
    Ok(PathBuf::from(OsString::from_vec(path)))
}

pub fn meets(token: &[u32; 8], requirement: &str) -> io::Result<()> {
    let requirement = SecRequirement::from_str(requirement).map_err(io::Error::other)?;
    running_code(token)?
        .check_validity(Flags::NONE, &requirement)
        .map_err(io::Error::other)
}

pub fn runs_only_signed_code(token: &[u32; 8]) -> io::Result<bool> {
    if meets(token, NO_WAY_IN_FOR_OTHER_CODE).is_err() {
        return Ok(false);
    }
    let status = live_status(&running_code(token)?)?;
    Ok(status & HARDENED_RUNTIME != 0 && status & DEBUGGED == 0)
}

fn live_status(code: &SecCode) -> io::Result<i64> {
    let mut information: CFDictionaryRef = std::ptr::null();
    let result = unsafe {
        SecCodeCopySigningInformation(
            code.as_concrete_TypeRef().cast(),
            LIVE_STATUS,
            &raw mut information,
        )
    };
    if result != 0 || information.is_null() {
        return Err(invalid("macOS gave no signing information"));
    }
    let information: CFDictionary<CFString, CFType> =
        unsafe { CFDictionary::wrap_under_create_rule(information) };
    let key = unsafe { CFString::wrap_under_get_rule(kSecCodeInfoStatus) };
    information
        .find(&key)
        .and_then(|status| status.downcast::<CFNumber>())
        .and_then(|status| status.to_i64())
        .ok_or_else(|| invalid("macOS gave no code status"))
}

fn running_code(token: &[u32; 8]) -> io::Result<SecCode> {
    let bytes: Vec<u8> = token.iter().flat_map(|word| word.to_ne_bytes()).collect();
    let data = CFData::from_buffer(&bytes);
    let mut caller = GuestAttributes::new();
    caller.set_audit_token(data.as_concrete_TypeRef());
    SecCode::copy_guest_with_attribues(None, &caller, Flags::NONE).map_err(io::Error::other)
}

pub fn has_as_standard_stream(process_id: u32, end: SocketEnd) -> io::Result<bool> {
    let process_id = c_int::try_from(process_id).map_err(io::Error::other)?;
    for file in open_files(process_id)? {
        let is_socket = file.proc_fdtype == libc::PROX_FDTYPE_SOCKET as u32;
        if is_socket
            && STANDARD_STREAMS.contains(&file.proc_fd)
            && socket_info(process_id, file.proc_fd)?[PSI_SOI_SO_WORD] == end.0
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn is_only_holder(process_id: u32, end: SocketEnd) -> io::Result<bool> {
    let process_id = c_int::try_from(process_id).map_err(io::Error::other)?;
    is_held_once(|| {
        let held = held_socket(process_id, end)?;
        Ok(held.map_or(PROC_FP_SHARED, |info| status(&info)))
    })
}

pub fn is_own_only_holder(socket: BorrowedFd<'_>) -> io::Result<bool> {
    let own_process = std::process::id() as c_int;
    is_held_once(|| socket_info(own_process, socket.as_raw_fd()).map(|info| status(&info)))
}

fn is_held_once(look: impl Fn() -> io::Result<u32>) -> io::Result<bool> {
    let closes_on_exec = look()? & PROC_FP_CLEXEC != 0;
    Ok(closes_on_exec && look()? & (PROC_FP_CLEXEC | PROC_FP_SHARED) == PROC_FP_CLEXEC)
}

fn held_socket(process_id: c_int, end: SocketEnd) -> io::Result<Option<SocketFdinfo>> {
    for file in open_files(process_id)? {
        if file.proc_fdtype != libc::PROX_FDTYPE_SOCKET as u32 {
            continue;
        }
        match socket_info(process_id, file.proc_fd) {
            Ok(info) if info[PSI_SOI_SO_WORD] == end.0 => return Ok(Some(info)),
            Err(error) if !is_another_file_now(&error) => return Err(error),
            Ok(_) | Err(_) => {}
        }
    }
    Ok(None)
}

fn is_another_file_now(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(libc::EBADF | libc::ENOTSOCK))
}

fn status(info: &SocketFdinfo) -> u32 {
    (info[PFI_FI_STATUS_WORD] >> PFI_FI_STATUS_SHIFT) as u32
}

pub fn other_end(socket: BorrowedFd<'_>) -> io::Result<u64> {
    let own_process = std::process::id() as c_int;
    match socket_info(own_process, socket.as_raw_fd())?[PSI_PRI_UN_UNSI_CONN_SO_WORD] {
        0 => Err(io::Error::from(io::ErrorKind::NotConnected)),
        end => Ok(end),
    }
}

pub fn waiting_bytes(socket: BorrowedFd<'_>) -> io::Result<usize> {
    let mut waiting: c_int = 0;
    let code = unsafe { libc::ioctl(socket.as_raw_fd(), libc::FIONREAD, &raw mut waiting) };
    if code != 0 {
        return Err(io::Error::last_os_error());
    }
    usize::try_from(waiting).map_err(io::Error::other)
}

fn open_files(process_id: c_int) -> io::Result<Vec<libc::proc_fdinfo>> {
    let file_bytes = mem::size_of::<libc::proc_fdinfo>();
    let list = |buffer: *mut c_void, bytes: usize| -> io::Result<usize> {
        let bytes = c_int::try_from(bytes).map_err(io::Error::other)?;
        let used =
            unsafe { libc::proc_pidinfo(process_id, libc::PROC_PIDLISTFDS, 0, buffer, bytes) };
        usize::try_from(used)
            .ok()
            .filter(|used| *used > 0)
            .ok_or_else(io::Error::last_os_error)
    };
    let mut room = list(std::ptr::null_mut(), 0)? / file_bytes + SPARE_FILES;
    loop {
        let mut files: Vec<libc::proc_fdinfo> = Vec::with_capacity(room);
        let used = list(files.as_mut_ptr().cast(), room * file_bytes)? / file_bytes;
        if used < room {
            unsafe { files.set_len(used) };
            return Ok(files);
        }
        room *= 2;
    }
}

fn socket_info(process_id: c_int, file: c_int) -> io::Result<SocketFdinfo> {
    let mut info = [0_u64; SOCKET_FDINFO_WORDS];
    let bytes = mem::size_of_val(&info) as c_int;
    let used = unsafe {
        libc::proc_pidfdinfo(
            process_id,
            file,
            PROC_PIDFDSOCKETINFO,
            info.as_mut_ptr().cast(),
            bytes,
        )
    };
    if used != bytes {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

fn invalid(problem: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, problem)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::{AsFd, OwnedFd};
    use std::os::unix::net::UnixStream;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::super::{AuditToken, SocketEnd, waiting_bytes};
    use super::*;

    const LOOKS: usize = 20_000;
    const WAIT: Duration = Duration::from_secs(10);
    const NETCAT: &str = "/usr/bin/nc";
    const APPLE_NETCAT: &str = r#"anchor apple and identifier "com.apple.nc""#;

    fn cat_with_the_socket_as_output(socket: UnixStream) -> Child {
        Command::new("/bin/cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::from(OwnedFd::from(socket)))
            .spawn()
            .unwrap()
    }

    fn until_true(is_true: impl Fn() -> bool) {
        let started = Instant::now();
        while !is_true() {
            assert!(started.elapsed() < WAIT, "it stayed false");
        }
    }

    fn end(child: &mut Child) {
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn the_token_names_the_process_that_wrote_last_not_the_one_that_connected() {
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        let mut copy = theirs.try_clone().unwrap();
        copy.write_all(b"a").unwrap();
        let connected = AuditToken::of_last_caller(ours.as_fd()).unwrap();
        assert_eq!(connected.process_id(), std::process::id());

        let mut cat = cat_with_the_socket_as_output(theirs);
        cat.stdin.as_mut().unwrap().write_all(b"b").unwrap();
        ours.read_exact(&mut [0; 2]).unwrap();
        let after_cat = AuditToken::of_last_caller(ours.as_fd()).unwrap();
        assert_eq!(after_cat.process_id(), cat.id());
        assert_eq!(after_cat.program().unwrap(), PathBuf::from("/bin/cat"));

        copy.write_all(b"c").unwrap();
        assert_eq!(AuditToken::of_last_caller(ours.as_fd()).unwrap(), connected);
        end(&mut cat);
    }

    #[test]
    fn no_token_comes_from_a_file_or_a_program_that_is_gone() {
        let file = File::open("/dev/null").unwrap();
        assert!(AuditToken::of_last_caller(file.as_fd()).is_err());

        let (mut ours, theirs) = UnixStream::pair().unwrap();
        let mut cat = cat_with_the_socket_as_output(theirs);
        cat.stdin.as_mut().unwrap().write_all(b"b").unwrap();
        ours.read_exact(&mut [0; 1]).unwrap();
        end(&mut cat);
        assert!(AuditToken::of_last_caller(ours.as_fd()).is_err());
    }

    #[test]
    fn a_socket_as_standard_output_is_found() {
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        let mut cat = cat_with_the_socket_as_output(theirs.try_clone().unwrap());
        cat.stdin.as_mut().unwrap().write_all(b"b").unwrap();
        ours.read_exact(&mut [0; 1]).unwrap();
        let caller = AuditToken::of_last_caller(ours.as_fd()).unwrap();
        let caller_end = SocketEnd::of_caller(ours.as_fd()).unwrap();
        assert!(caller.has_as_standard_stream(caller_end).unwrap());
        let other_socket = SocketEnd::of_caller(theirs.as_fd()).unwrap();
        assert!(!caller.has_as_standard_stream(other_socket).unwrap());
        end(&mut cat);
    }

    #[test]
    fn only_one_open_file_in_one_process_makes_an_only_holder() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let this_process = AuditToken::of_last_caller(ours.as_fd()).unwrap();
        let their_end = SocketEnd::of_caller(ours.as_fd()).unwrap();
        let is_held_once_by_end = || this_process.is_only_holder_of(their_end).unwrap();
        let is_held_once_by_file = || is_own_only_holder(theirs.as_fd()).unwrap();
        until_true(is_held_once_by_end);
        until_true(is_held_once_by_file);
        let copy = theirs.try_clone().unwrap();
        assert!(!is_held_once_by_end());
        assert!(!is_held_once_by_file());
        let mut cat = cat_with_the_socket_as_output(copy);
        assert!(!is_held_once_by_end());
        assert!(!is_held_once_by_file());
        end(&mut cat);
        until_true(is_held_once_by_end);
        until_true(is_held_once_by_file);
    }

    #[test]
    fn a_socket_that_programs_inherit_has_no_only_holder() {
        let (_ours, theirs) = UnixStream::pair().unwrap();
        let set_flags = |flags: c_int| unsafe {
            assert_eq!(libc::fcntl(theirs.as_raw_fd(), libc::F_SETFD, flags), 0);
        };
        set_flags(0);
        assert!(!is_own_only_holder(theirs.as_fd()).unwrap());
        set_flags(libc::FD_CLOEXEC);
        until_true(|| is_own_only_holder(theirs.as_fd()).unwrap());
    }

    #[test]
    fn a_process_without_the_socket_isnt_its_only_holder() {
        let (ours, _theirs) = UnixStream::pair().unwrap();
        let their_end = SocketEnd::of_caller(ours.as_fd()).unwrap();
        let mut cat = Command::new("/bin/cat")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        assert!(!is_only_holder(cat.id(), their_end).unwrap());
        end(&mut cat);
    }

    #[test]
    fn a_look_goes_on_while_other_files_open_and_close() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let this_process = AuditToken::of_last_caller(ours.as_fd()).unwrap();
        let their_end = SocketEnd::of_caller(ours.as_fd()).unwrap();
        drop(theirs);
        let is_done = AtomicBool::new(false);
        let failed = thread::scope(|scope| {
            scope.spawn(|| {
                while !is_done.load(Ordering::Relaxed) {
                    drop(UnixStream::pair().unwrap());
                    drop([(); 2].map(|()| File::open("/dev/null").unwrap()));
                }
            });
            let failed = (0..LOOKS).find_map(|_| this_process.is_only_holder_of(their_end).err());
            is_done.store(true, Ordering::Relaxed);
            failed
        });
        assert!(failed.is_none(), "{failed:?}");
    }

    #[test]
    fn a_system_program_is_hardened_and_meets_only_its_own_requirement() {
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("s");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let mut netcat = Command::new(NETCAT)
            .arg("-U")
            .arg(&socket)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        netcat.stdin.as_mut().unwrap().write_all(b"a").unwrap();
        let (mut ours, _) = listener.accept().unwrap();
        ours.read_exact(&mut [0; 1]).unwrap();
        let caller = AuditToken::of_last_caller(ours.as_fd()).unwrap();
        caller.meets(APPLE_NETCAT).unwrap();
        assert!(caller.runs_only_signed_code().unwrap());
        for other in [
            r#"anchor apple and identifier "com.apple.cat""#,
            r#"anchor apple generic and identifier "com.apple.nc" and certificate leaf[subject.OU] = "ABCDE12345""#,
            "not a requirement",
        ] {
            assert!(caller.meets(other).is_err(), "{other}");
        }
        end(&mut netcat);
    }

    #[test]
    fn waiting_bytes_are_counted() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        assert_eq!(waiting_bytes(ours.as_fd()).unwrap(), 0);
        theirs.write_all(b"12345").unwrap();
        assert_eq!(waiting_bytes(ours.as_fd()).unwrap(), 5);
    }
}
