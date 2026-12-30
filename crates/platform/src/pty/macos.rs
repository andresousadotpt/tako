use crate::running::every_id;

const NAME_BYTES: usize = 256;

pub fn processes_of(session: libc::pid_t) -> Vec<libc::pid_t> {
    every_id()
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
