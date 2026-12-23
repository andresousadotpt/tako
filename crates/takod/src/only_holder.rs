use std::io;
use std::os::fd::AsFd;

use tako_platform::caller;
use tako_platform::only_holder::{LIMIT, PAUSE};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::time::{Instant, sleep};

pub async fn close_unless_only_holder<S>(mut socket: S) -> Option<S>
where
    S: AsFd + AsyncWrite + Unpin,
{
    if becomes_true(|| caller::is_only_holder(socket.as_fd())).await {
        return Some(socket);
    }
    tracing::warn!("closed a new connection: takod isn't its only holder");
    let _ = socket.shutdown().await;
    None
}

pub async fn becomes_true(is_only_holder: impl Fn() -> io::Result<bool>) -> bool {
    let deadline = Instant::now() + LIMIT;
    loop {
        if matches!(is_only_holder(), Ok(true)) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(PAUSE).await;
    }
}
