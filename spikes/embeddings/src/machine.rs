use anyhow::{Result, ensure};
use serde_json::{Value, json};

const MEGABYTE: u64 = 1_000_000;

pub fn load_average() -> f64 {
    let mut averages = [0.0; 1];
    unsafe { libc::getloadavg(averages.as_mut_ptr(), 1) };
    (averages[0] * 10.0).round() / 10.0
}

pub fn footprint() -> Result<Value> {
    let mut usage = unsafe { std::mem::zeroed::<libc::rusage_info_v4>() };
    let status = unsafe {
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V4,
            (&raw mut usage).cast(),
        )
    };
    ensure!(status == 0, "proc_pid_rusage failed");
    Ok(json!({
        "now_mb": usage.ri_phys_footprint / MEGABYTE,
        "peak_mb": usage.ri_lifetime_max_phys_footprint / MEGABYTE,
    }))
}
