use std::path::Path;

use tako_platform::sandbox::Confined;

use crate::confined_processes::end_every;

pub async fn end_what_a_crash_left(copy: &Path, own: &Path) {
    let Ok(confined) = Confined::to(copy, own) else {
        return;
    };
    if !end_every(&confined).await {
        tracing::warn!("a practice test from before takod stopped still runs");
    }
}
