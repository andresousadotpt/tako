use std::ffi::c_int;
use std::{io, mem, ptr};

use super::Running;

const SPARE_PROCESSES: usize = 64;
const KINFO_PROC_WORDS: usize = 648 / 8;
const KINFO_PROC_BYTES: usize = KINFO_PROC_WORDS * 8;
const KP_PROC_P_STARTTIME_TV_SEC: usize = 0;
const KP_PROC_P_STARTTIME_TV_USEC: usize = 8;
const KP_PROC_P_STAT: usize = 36;
const KP_EPROC_E_PPID: usize = 560;
const MICROS_IN_A_SECOND: u64 = 1_000_000;

pub fn look_up(process: u32) -> io::Result<Option<Running>> {
    let process = c_int::try_from(process).map_err(io::Error::other)?;
    match record_of(process)? {
        Some(record) if u32::from(record[KP_PROC_P_STAT]) != libc::SZOMB => {
            running(&record).map(Some)
        }
        _ => Ok(None),
    }
}

pub fn every_id() -> Vec<libc::pid_t> {
    let mut room = count(unsafe { libc::proc_listallpids(ptr::null_mut(), 0) }) + SPARE_PROCESSES;
    loop {
        let mut processes = vec![0; room];
        let bytes = (room * mem::size_of::<libc::pid_t>()) as libc::c_int;
        let found = count(unsafe { libc::proc_listallpids(processes.as_mut_ptr().cast(), bytes) });
        if found < room {
            processes.truncate(found);
            return processes;
        }
        room *= 2;
    }
}

pub fn is_yours(process: libc::pid_t) -> bool {
    let mut found = mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = mem::size_of::<libc::proc_bsdinfo>() as c_int;
    let filled = unsafe {
        libc::proc_pidinfo(
            process,
            libc::PROC_PIDTBSDINFO,
            0,
            found.as_mut_ptr().cast(),
            size,
        )
    };
    filled == size && unsafe { found.assume_init().pbi_uid == libc::getuid() }
}

fn count(answer: libc::c_int) -> usize {
    usize::try_from(answer).unwrap_or(0)
}

fn record_of(process: c_int) -> io::Result<Option<[u8; KINFO_PROC_BYTES]>> {
    let mut name = [
        libc::CTL_KERN,
        libc::KERN_PROC,
        libc::KERN_PROC_PID,
        process,
    ];
    let mut words = [0_u64; KINFO_PROC_WORDS];
    let mut size = mem::size_of_val(&words);
    let code = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            name.len() as libc::c_uint,
            words.as_mut_ptr().cast(),
            &raw mut size,
            ptr::null_mut(),
            0,
        )
    };
    if code != 0 {
        return Err(io::Error::last_os_error());
    }
    match size {
        0 => Ok(None),
        KINFO_PROC_BYTES => Ok(Some(bytes_of(&words))),
        _ => Err(invalid()),
    }
}

fn bytes_of(words: &[u64; KINFO_PROC_WORDS]) -> [u8; KINFO_PROC_BYTES] {
    let mut bytes = [0_u8; KINFO_PROC_BYTES];
    for (chunk, word) in bytes.as_chunks_mut().0.iter_mut().zip(words) {
        *chunk = word.to_ne_bytes();
    }
    bytes
}

fn running(record: &[u8; KINFO_PROC_BYTES]) -> io::Result<Running> {
    let seconds = i64::from_ne_bytes(field(record, KP_PROC_P_STARTTIME_TV_SEC)?);
    let micros = i32::from_ne_bytes(field(record, KP_PROC_P_STARTTIME_TV_USEC)?);
    let parent = i32::from_ne_bytes(field(record, KP_EPROC_E_PPID)?);
    let seconds = u64::try_from(seconds).map_err(io::Error::other)?;
    let micros = u64::try_from(micros).map_err(io::Error::other)?;
    Ok(Running {
        started_micros: seconds * MICROS_IN_A_SECOND + micros,
        parent: u32::try_from(parent).map_err(io::Error::other)?,
    })
}

fn field<const BYTES: usize>(record: &[u8], start: usize) -> io::Result<[u8; BYTES]> {
    record
        .get(start..start + BYTES)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(invalid)
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "macOS gave an unknown process record",
    )
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::thread::sleep;
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::process;

    const NO_PROCESS: u32 = 99_999_999;

    #[test]
    fn this_process_has_its_own_start_time_and_parent() {
        let seen = look_up(std::process::id()).unwrap().unwrap();
        let started = process::started_at().unwrap();
        let since_epoch = started.duration_since(SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(u128::from(seen.started_micros), since_epoch.as_micros());
        assert_eq!(seen.parent, std::os::unix::process::parent_id());
    }

    #[test]
    fn a_process_of_another_user_is_seen() {
        assert!(look_up(1).unwrap().is_some());
        assert!(!is_yours(1));
    }

    #[test]
    fn a_process_that_doesnt_exist_isnt_running() {
        assert_eq!(look_up(NO_PROCESS).unwrap(), None);
    }

    #[test]
    fn a_child_that_ended_isnt_running_even_before_its_parent_reads_the_exit() {
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let seen = look_up(child.id()).unwrap().unwrap();
        assert_eq!(seen.parent, std::process::id());
        child.kill().unwrap();
        while look_up(child.id()).unwrap().is_some() {
            sleep(Duration::from_millis(5));
        }
        child.wait().unwrap();
        assert_eq!(look_up(child.id()).unwrap(), None);
    }
}
