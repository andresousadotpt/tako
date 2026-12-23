use std::io;

use tokio::process::Command;

const FIRST_AFTER_STDERR: libc::c_int = libc::STDERR_FILENO + 1;

pub fn keep_only_the_streams(command: &mut Command) {
    unsafe {
        command.pre_exec(close_the_rest_on_exec);
    }
}

fn close_the_rest_on_exec() -> io::Result<()> {
    let end = unsafe { libc::getdtablesize() };
    for descriptor in FIRST_AFTER_STDERR..end {
        unsafe {
            libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC);
        }
    }
    Ok(())
}
