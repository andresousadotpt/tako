use std::path::Path;
use std::time::Duration;

use tako_platform::sandbox::Confined;
use tokio::time::{sleep, timeout};

const GAP: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);
const EMPTY_LOOKS: usize = 2;

pub async fn end_every(confined: &Confined) -> bool {
    timeout(GAP, end_until_none_is_left(confined)).await.is_ok()
}

pub async fn end_what_a_crash_left(copy: &Path, own: &Path) {
    let Ok(confined) = Confined::to(copy, own) else {
        return;
    };
    if !end_every(&confined).await {
        tracing::warn!("a practice test from before takod stopped still runs");
    }
}

async fn end_until_none_is_left(confined: &Confined) {
    let mut empty_looks = 0;
    while empty_looks < EMPTY_LOOKS {
        let left = confined.every_process();
        empty_looks = if left.is_empty() { empty_looks + 1 } else { 0 };
        for process in left {
            unsafe { libc::kill(process, libc::SIGKILL) };
        }
        sleep(POLL).await;
    }
}
