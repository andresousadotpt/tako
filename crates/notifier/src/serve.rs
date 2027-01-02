use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use serde_json::Value;
use tako_platform::only_holder;
use tako_protocol::notifier::{NotificationClearParams, NotificationPostParams};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, Client, Outcome, Request, RpcError, method};

use crate::center::Center;

const LOOKS_EVERY: Duration = Duration::from_millis(100);

pub fn serve(takod: &Path, center: &dyn Center, ends_after: Duration) -> Result<(), CallError> {
    let client = only_holder::connect(takod).map_err(CallError::Io)?;
    client.hello(ClientKind::Notifier)?;
    client.listen_for_notifications()?;
    let mut last_work = Instant::now();
    while last_work.elapsed() < ends_after {
        let request = client.requests().recv_timeout(LOOKS_EVERY);
        if clear_what_takod_says(&client, center) {
            last_work = Instant::now();
        }
        match request {
            Ok(request) => {
                let outcome = answer(&request, center, takod);
                client.respond(request.id, outcome)?;
                last_work = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

fn answer(request: &Request, center: &dyn Center, takod: &Path) -> Outcome {
    if request.method != method::NOTIFICATION_POST {
        return Outcome::Failure(RpcError::method_not_found(&request.method));
    }
    let post = serde_json::from_value::<NotificationPostParams>(params_of(request.params.as_ref()));
    let posted = post.map(|post| center.post(&post, takod));
    match posted.and_then(serde_json::to_value) {
        Ok(posted) => Outcome::Success(posted),
        Err(_) => Outcome::Failure(RpcError::invalid_params("post")),
    }
}

fn clear_what_takod_says(client: &Client, center: &dyn Center) -> bool {
    let news: Vec<_> = client.notifications().try_iter().collect();
    let clears = news
        .iter()
        .filter(|news| news.method == method::NOTIFICATION_CLEAR)
        .filter_map(|news| {
            serde_json::from_value::<NotificationClearParams>(params_of(news.params.as_ref())).ok()
        });
    let mut has_cleared = false;
    for clear in clears {
        center.clear(&clear.keys);
        has_cleared = true;
    }
    has_cleared
}

fn params_of(params: Option<&Value>) -> Value {
    params.cloned().unwrap_or_default()
}
