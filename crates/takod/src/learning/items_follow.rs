use std::sync::Arc;

use tako_protocol::types::SessionId;

use crate::daemon::Daemon;
use crate::practice::{Shelf, follow_the_code};

pub async fn items_follow_the_code(daemon: &Arc<Daemon>, session: &SessionId) {
    let Ok(file) = daemon.session_file(session) else {
        return;
    };
    let git = daemon.git().await;
    let home = daemon.config().home.clone();
    let follow = move || {
        for own in &file.repos {
            let shelf = Shelf::of(&home, Some(&own.repo));
            if let Err(error) = follow_the_code(&git, &own.folder, &shelf) {
                tracing::warn!(%error, "can't follow the code of practice items");
            }
        }
    };
    if let Err(error) = tokio::task::spawn_blocking(follow).await {
        tracing::warn!(%error, "following the code of practice items stopped");
    }
}
