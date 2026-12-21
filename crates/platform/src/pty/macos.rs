use std::mem;
use std::ptr;

const SPARE_PROCESSES: usize = 64;
const NAME_BYTES: usize = 256;

pub fn processes_of(session: libc::pid_t) -> Vec<libc::pid_t> {
    every_process()
        .into_iter()
        .filter(|process| unsafe { libc::getsid(*process) } == session)
        .collect()
}

pub fn name_of(process: libc::pid_t) -> Option<String> {
    let mut name = [0_u8; NAME_BYTES];
    let length = unsafe { libc::proc_name(process, name.as_mut_ptr().cast(), NAME_BYTES as u32) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    Some(String::from_utf8_lossy(&name[..length]).into_owned())
}

fn every_process() -> Vec<libc::pid_t> {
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

fn count(answer: libc::c_int) -> usize {
    usize::try_from(answer).unwrap_or(0)
}
