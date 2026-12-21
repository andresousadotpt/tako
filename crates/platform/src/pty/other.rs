pub fn processes_of(_: libc::pid_t) -> Vec<libc::pid_t> {
    Vec::new()
}

pub fn name_of(_: libc::pid_t) -> Option<String> {
    None
}
