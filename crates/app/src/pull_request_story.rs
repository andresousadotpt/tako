mod head;
mod stopped;

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, PathPromptOptions, ScrollHandle, Subscription,
    Task,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::CallError;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::error::RpcError;
use tako_protocol::git_host::{HostNotReadyData, NotReadyReason};
use tako_protocol::pull_request::story::{PullRequestReading, PullRequestToRead};
use tako_protocol::types::{Empty, SessionId};
use tako_terminal::visible;

use self::stopped::Stopped;
use crate::connection::Connection;
use crate::labels;
use crate::labels::pull_request_story::{CHOOSE, cant_find_it, cant_open};
use crate::session_view::AskAnAgent;

pub struct PullRequestStory {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    calling: Option<Task<()>>,
    error: Option<String>,
    output_scroll: ScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<AskAnAgent> for PullRequestStory {}

impl PullRequestStory {
    pub fn new(
        connection: Entity<Connection>,
        cx: &mut Context<PullRequestStory>,
    ) -> PullRequestStory {
        PullRequestStory {
            _subscription: cx.observe(&connection, |_, _, cx| cx.notify()),
            connection,
            session: None,
            calling: None,
            error: None,
            output_scroll: ScrollHandle::new(),
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<PullRequestStory>) {
        self.session = session;
        self.calling = None;
        self.error = None;
        self.output_scroll = ScrollHandle::new();
        cx.notify();
    }

    fn theirs<'a>(&self, cx: &'a App) -> Option<&'a PullRequestToRead> {
        let live = self.connection.read(cx).live_sessions();
        let info = live.session(self.session.as_ref()?)?.info();
        info.pull_request.as_ref()
    }

    pub fn head(&self, cx: &Context<PullRequestStory>) -> Option<AnyElement> {
        let theirs = self.theirs(cx)?;
        let read = theirs.done()?;
        Some(head::head(&theirs.link, read, cx))
    }

    pub fn instead_of_the_story(&self, cx: &Context<PullRequestStory>) -> Option<AnyElement> {
        let theirs = self.theirs(cx)?;
        let stopped = match &theirs.reading {
            PullRequestReading::Done { .. } => return None,
            PullRequestReading::Loading => Stopped::Loading,
            PullRequestReading::NeedsAFolder => Stopped::NeedsAFolder,
            PullRequestReading::NotReady { problem } => not_ready(problem),
            PullRequestReading::NotFound => Stopped::CantOpen {
                why: Some(cant_find_it(theirs.link.host_type)),
                output: String::new(),
            },
            PullRequestReading::Failed { output } => Stopped::CantOpen {
                why: None,
                output: output.clone(),
            },
        };
        Some(self.render_stopped(&theirs.link, stopped, cx))
    }

    pub fn try_again(&mut self, cx: &mut Context<PullRequestStory>) {
        self.read_again(None, cx);
    }

    pub fn choose_its_folder(&mut self, cx: &mut Context<PullRequestStory>) {
        if self.calling.is_some() {
            return;
        }
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(CHOOSE.into()),
        });
        self.calling = Some(cx.spawn(async move |view, cx| {
            let picked = match picking.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Ok(None),
            };
            view.update(cx, |view, cx| view.folder_picked(picked, cx))
                .ok();
        }));
    }

    fn folder_picked(
        &mut self,
        picked: Result<Option<PathBuf>, String>,
        cx: &mut Context<PullRequestStory>,
    ) {
        self.calling = None;
        match picked {
            Ok(Some(folder)) => self.read_again(Some(folder), cx),
            Ok(None) => {}
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn read_again(&mut self, folder: Option<PathBuf>, cx: &mut Context<PullRequestStory>) {
        let Some(session) = self.session.clone().filter(|_| self.calling.is_none()) else {
            return;
        };
        let reading = self.connection.update(cx, |connection, cx| {
            connection.read_pull_request_again(session, folder, cx)
        });
        self.wait_for(reading, cx);
    }

    pub fn show_new_commits(&mut self, cx: &mut Context<PullRequestStory>) {
        let Some(session) = self.session.clone().filter(|_| self.calling.is_none()) else {
            return;
        };
        let showing = self.connection.update(cx, |connection, cx| {
            connection.show_new_commits(session, cx)
        });
        self.wait_for(showing, cx);
    }

    fn wait_for(
        &mut self,
        call: Task<Result<Empty, CallError>>,
        cx: &mut Context<PullRequestStory>,
    ) {
        self.error = None;
        self.calling = Some(cx.spawn(async move |view, cx| {
            let answer = call.await;
            view.update(cx, |view, cx| {
                view.calling = None;
                view.error = answer.err().map(|error| visible(&error.to_string()));
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn ask_an_agent(&mut self, output: String, cx: &mut Context<PullRequestStory>) {
        let (Some(session), Some(theirs)) = (self.session.clone(), self.theirs(cx)) else {
            return;
        };
        let ask = AskAnAgent {
            source: ErrorSource::PullRequest { session },
            shown: ShownError {
                message: cant_open(&theirs.link),
                output,
                at: labels::in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: None,
        };
        cx.emit(ask);
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<PullRequestStory>,
    ) {
        let is_ours = |source: &ErrorSource| matches!(source, ErrorSource::PullRequest { session } if Some(session) == self.session.as_ref());
        self.error = error
            .filter(|(source, _)| is_ours(source))
            .map(|(_, error)| error.clone());
        cx.notify();
    }
}

fn not_ready(problem: &HostNotReadyData) -> Stopped {
    let signed_out = (problem.reason == NotReadyReason::SignedOut)
        .then(|| Stopped::signed_out(problem))
        .flatten();
    signed_out.unwrap_or_else(|| Stopped::CantOpen {
        why: Some(RpcError::host_not_ready(problem.clone()).message),
        output: problem.output.clone().unwrap_or_default(),
    })
}
