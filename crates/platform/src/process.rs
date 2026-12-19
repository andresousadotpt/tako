use std::mem;
use std::time::{Duration, SystemTime};

pub fn started_at() -> Option<SystemTime> {
    let info = own_bsd_info()?;
    let since_epoch =
        Duration::from_secs(info.pbi_start_tvsec) + Duration::from_micros(info.pbi_start_tvusec);
    SystemTime::UNIX_EPOCH.checked_add(since_epoch)
}

pub fn time_since_start() -> Option<Duration> {
    SystemTime::now().duration_since(started_at()?).ok()
}

fn own_bsd_info() -> Option<libc::proc_bsdinfo> {
    let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
    let size = mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let written = unsafe {
        libc::proc_pidinfo(
            std::process::id() as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    (written == size).then_some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_started_in_the_past() {
        let since_start = time_since_start().unwrap();
        assert!(since_start < Duration::from_secs(3600));
    }
}
