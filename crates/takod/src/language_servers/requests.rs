use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tokio::task::AbortHandle;

use super::running::Question;

#[derive(Default)]
pub struct Requests {
    newest: HashMap<(PathBuf, Question), AbortHandle>,
}

impl Requests {
    pub fn start(
        &mut self,
        file: &Path,
        question: &Question,
        request: impl Future<Output = ()> + Send + 'static,
    ) {
        self.newest.retain(|_, request| !request.is_finished());
        let newer = tokio::spawn(request).abort_handle();
        let older = self
            .newest
            .insert((file.to_path_buf(), question.family()), newer);
        if let Some(older) = older {
            older.abort();
        }
    }

    pub fn close(&mut self, file: &Path) {
        self.newest.retain(|(asked, _), request| {
            let is_closed = asked == file;
            if is_closed {
                request.abort();
            }
            !is_closed
        });
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::{
        CallDirection, CallId, CallsOf, CompletionAsked, PlaceKind, TextPlace,
    };
    use tokio::sync::oneshot;

    use super::*;

    const USES: Question = Question::Places(PlaceKind::Uses);

    struct Asked {
        answer: oneshot::Receiver<()>,
        _server: oneshot::Sender<()>,
    }

    fn ask(requests: &mut Requests, file: &str, question: Question) -> Asked {
        let (server, from_server) = oneshot::channel();
        let (reply, answer) = oneshot::channel();
        requests.start(Path::new(file), &question, async move {
            if from_server.await.is_ok() {
                let _ = reply.send(());
            }
        });
        Asked {
            answer,
            _server: server,
        }
    }

    async fn is_cancelled(asked: &mut Asked) -> bool {
        tokio::task::yield_now().await;
        matches!(
            asked.answer.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        )
    }

    #[tokio::test]
    async fn a_newer_request_of_the_same_kind_and_file_cancels_the_older_one() {
        let mut requests = Requests::default();
        let mut older = ask(&mut requests, "/work/a.rs", USES);
        let mut hover = ask(&mut requests, "/work/a.rs", Question::Hover);
        let mut elsewhere = ask(&mut requests, "/work/b.rs", USES);
        let mut newer = ask(&mut requests, "/work/a.rs", USES);
        assert!(is_cancelled(&mut older).await);
        for asked in [&mut hover, &mut elsewhere, &mut newer] {
            assert!(!is_cancelled(asked).await);
        }
    }

    #[tokio::test]
    async fn a_key_for_completion_cancels_what_typing_asked() {
        let mut requests = Requests::default();
        let typing = Question::Complete(CompletionAsked::Typing);
        let mut older = ask(&mut requests, "/work/a.rs", typing);
        let key = Question::Complete(CompletionAsked::Key);
        let mut newer = ask(&mut requests, "/work/a.rs", key);
        assert!(is_cancelled(&mut older).await);
        assert!(!is_cancelled(&mut newer).await);
    }

    #[tokio::test]
    async fn each_level_of_calls_has_its_own_request() {
        let calls = |of, direction| Question::Calls { of, direction };
        let at = |column| CallsOf::At(TextPlace { line: 1, column });
        let level = |id| CallsOf::Call(CallId(id));
        let mut requests = Requests::default();
        let mut ask = |question| ask(&mut requests, "/work/a.rs", question);
        let mut callers = ask(calls(at(4), CallDirection::Callers));
        let mut callees = ask(calls(at(6), CallDirection::Callees));
        let mut first = ask(calls(level(1), CallDirection::Callees));
        let mut again = ask(calls(level(1), CallDirection::Callees));
        let mut second = ask(calls(level(2), CallDirection::Callees));
        assert!(is_cancelled(&mut callers).await);
        assert!(is_cancelled(&mut first).await);
        for asked in [&mut callees, &mut again, &mut second] {
            assert!(!is_cancelled(asked).await);
        }
    }

    #[tokio::test]
    async fn an_answered_request_is_forgotten() {
        let mut requests = Requests::default();
        for id in 0..20 {
            let question = Question::Calls {
                of: CallsOf::Call(CallId(id)),
                direction: CallDirection::Callers,
            };
            requests.start(Path::new("/work/a.rs"), &question, async {});
            tokio::task::yield_now().await;
        }
        assert!(requests.newest.len() < 3, "{}", requests.newest.len());
    }

    #[tokio::test]
    async fn closing_a_file_cancels_its_requests() {
        let mut requests = Requests::default();
        let mut closed = ask(&mut requests, "/work/a.rs", USES);
        let mut open = ask(&mut requests, "/work/b.rs", USES);
        requests.close(Path::new("/work/a.rs"));
        assert!(is_cancelled(&mut closed).await);
        assert!(!is_cancelled(&mut open).await);
    }
}
