mod confirmed;
mod dialog;
pub mod failure;
mod failure_body;
mod notice;
pub mod question;
pub mod question_body;
pub mod row;
mod terminals;

use std::collections::{BTreeMap, VecDeque};
use std::env;
use std::time::Duration;

use gpui::{
    Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled,
    Subscription, Task, Window, div,
};
use gpui_kit_assets::IconName;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::session::{ArmState, SessionDeleteResult};
use tako_protocol::types::{SessionId, SessionState, SessionSummary};
use tako_protocol::{CallError, code};

use self::confirmed::{Confirmed, Unconfirmed};
use self::failure::Failure;
use self::question::{KeptLine, Question, QuestionKind, RepoFolders, kept_lines};
use self::question_body::SaveInstead;
use self::row::{DeleteState, add_missing};
use crate::actions::DeleteShownSession;
use crate::connection::Connection;
use crate::labels;
use crate::palette::registry::{PaletteAction, When};
use crate::sessions;

const SLOW: Duration = Duration::from_millis(300);

pub const PALETTE_ACTIONS: &[PaletteAction] = &[PaletteAction {
    name: question::DELETE_SESSION,
    keywords: &["remove"],
    icon: IconName::Trash,
    when: When::NoArmWorks,
    action: || Box::new(DeleteShownSession),
}];

pub enum DeleteEvent {
    Running(SessionId),
    Stays(SessionId),
    Deleted(SessionId),
    Failed(SessionId),
    SaveAsAFolder(SessionId),
    AskAnAgent {
        source: ErrorSource,
        shown: ShownError,
    },
}

impl EventEmitter<DeleteEvent> for DeleteSession {}

#[derive(Clone)]
struct Named {
    title: String,
    folders: RepoFolders,
}

struct Deleting {
    summary: Option<(usize, SessionSummary)>,
    is_shown: bool,
    _shows_when_slow: Task<()>,
}

struct Failed {
    named: Named,
    confirmed: Confirmed,
    failure: Failure,
    at: String,
    ask_error: Option<String>,
    was_listed: bool,
}

struct Asking {
    named: Named,
    questions: VecDeque<Question>,
    confirmed: Confirmed,
}

enum Content {
    Asking(Box<Asking>),
    Failed(SessionId),
}

struct Open {
    content: Content,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

pub struct DeleteSession {
    connection: Entity<Connection>,
    dialog: Option<Open>,
    waiting: VecDeque<Asking>,
    deleting: BTreeMap<SessionId, Deleting>,
    failed: BTreeMap<SessionId, Failed>,
    kept: Vec<KeptLine>,
    _subscription: Subscription,
}

pub fn has_a_busy_arm(connection: &Connection, session: &SessionId) -> bool {
    match connection.live_sessions().session(session) {
        Some(live) => live
            .info()
            .arms
            .iter()
            .any(|arm| arm.in_turn || arm.state == ArmState::Attached),
        None => connection
            .session(session)
            .is_some_and(|summary| summary.state == SessionState::Running),
    }
}

impl DeleteSession {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<DeleteSession>,
    ) -> DeleteSession {
        let subscription = cx.observe_in(&connection, window, |delete, _, window, cx| {
            delete.forget_gone_sessions(window, cx)
        });
        DeleteSession {
            connection,
            dialog: None,
            waiting: VecDeque::new(),
            deleting: BTreeMap::new(),
            failed: BTreeMap::new(),
            kept: Vec::new(),
            _subscription: subscription,
        }
    }

    pub fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn state(&self, session: &SessionId) -> Option<DeleteState> {
        if self.is_deleting(session) {
            Some(DeleteState::Deleting)
        } else {
            self.failed
                .contains_key(session)
                .then_some(DeleteState::Failed)
        }
    }

    pub fn is_deleting(&self, session: &SessionId) -> bool {
        self.deleting
            .get(session)
            .is_some_and(|deleting| deleting.is_shown)
    }

    pub fn with_deleting(&self, sessions: Vec<SessionSummary>) -> Vec<SessionSummary> {
        let deleting = self.deleting.values();
        add_missing(sessions, deleting.filter_map(|one| one.summary.as_ref()))
    }

    #[cfg(test)]
    pub fn question(&self) -> Option<&Question> {
        match &self.dialog.as_ref()?.content {
            Content::Asking(asking) => asking.questions.front(),
            Content::Failed(_) => None,
        }
    }

    #[cfg(test)]
    pub fn failure(&self) -> Option<&Failure> {
        match &self.dialog.as_ref()?.content {
            Content::Asking(_) => None,
            Content::Failed(session) => Some(&self.failed.get(session)?.failure),
        }
    }

    #[cfg(test)]
    pub fn kept(&self) -> &[KeptLine] {
        &self.kept
    }

    pub fn start(&mut self, session: SessionId, window: &Window, cx: &mut Context<DeleteSession>) {
        if self.dialog.is_some() || self.deleting.contains_key(&session) {
            return;
        }
        self.failed.remove(&session);
        self.track(&session, false, cx);
        let loading = self.connection.update(cx, |connection, cx| {
            connection.load_session(session.clone(), cx)
        });
        cx.spawn_in(window, async move |this, cx| {
            let _ = loading.await;
            this.update_in(cx, |delete, window, cx| {
                let named = delete.named(&session, cx);
                let takod = delete.connection.read(cx).generation();
                delete.call_takod(Confirmed::nothing(session, takod), named, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn named(&self, session: &SessionId, cx: &Context<DeleteSession>) -> Named {
        let connection = self.connection.read(cx);
        Named {
            title: sessions::title_of(session, connection.sessions()),
            folders: connection
                .live_sessions()
                .session(session)
                .map(|live| RepoFolders::of(live.info()))
                .unwrap_or_default(),
        }
    }

    pub fn track(&mut self, session: &SessionId, at_once: bool, cx: &mut Context<DeleteSession>) {
        let sessions = self.connection.read(cx).sessions();
        let summary = sessions
            .iter()
            .position(|summary| &summary.session == session)
            .map(|place| (place, sessions[place].clone()));
        let slow = session.clone();
        let is_slow = cx.background_executor().timer(SLOW);
        let shows_when_slow = cx.spawn(async move |this, cx| {
            is_slow.await;
            this.update(cx, |delete, cx| delete.show_deleting(&slow, cx))
                .ok();
        });
        let deleting = Deleting {
            summary,
            is_shown: false,
            _shows_when_slow: shows_when_slow,
        };
        self.deleting.insert(session.clone(), deleting);
        if at_once {
            self.show_deleting(session, cx);
        }
    }

    pub fn show_deleting(&mut self, session: &SessionId, cx: &mut Context<DeleteSession>) {
        let Some(deleting) = self.deleting.get_mut(session) else {
            return;
        };
        if !deleting.is_shown {
            deleting.is_shown = true;
            cx.emit(DeleteEvent::Running(session.clone()));
            cx.notify();
        }
    }

    fn send(
        &mut self,
        confirmed: Confirmed,
        named: Named,
        window: &Window,
        cx: &mut Context<DeleteSession>,
    ) {
        self.track(&confirmed.params.session, !confirmed.is_nothing(), cx);
        self.call_takod(confirmed, named, window, cx);
    }

    fn call_takod(
        &mut self,
        confirmed: Confirmed,
        named: Named,
        window: &Window,
        cx: &mut Context<DeleteSession>,
    ) {
        let confirmed = confirmed.still_true_for(self.connection.read(cx).generation());
        let params = confirmed.params.clone();
        let calling = self
            .connection
            .update(cx, |connection, cx| connection.delete_session(params, cx));
        cx.spawn_in(window, async move |this, cx| {
            let answer = calling.await;
            this.update_in(cx, |delete, window, cx| {
                delete.answered(confirmed, named, answer, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn answered(
        &mut self,
        confirmed: Confirmed,
        named: Named,
        answer: Result<SessionDeleteResult, CallError>,
        window: &mut Window,
        cx: &mut Context<DeleteSession>,
    ) {
        let session = confirmed.params.session.clone();
        self.deleting.remove(&session);
        match answer {
            Ok(deleted) => {
                let kept = kept_lines(&named.title, &deleted.kept_branches, &named.folders);
                if !kept.is_empty() {
                    self.kept = kept;
                }
                cx.emit(DeleteEvent::Deleted(session));
            }
            Err(error) if self.is_gone(&session, &error, cx) => {
                cx.emit(DeleteEvent::Deleted(session));
            }
            Err(error) => match Unconfirmed::of(&error) {
                Some(unconfirmed) => self.ask(confirmed, named, unconfirmed, window, cx),
                None => self.fail(confirmed, named, &error, cx),
            },
        }
        cx.notify();
    }

    fn is_gone(&self, session: &SessionId, error: &CallError, cx: &Context<DeleteSession>) -> bool {
        matches!(error, CallError::Rpc(error) if error.code == code::NOT_FOUND)
            && self.connection.read(cx).session(session).is_none()
    }

    fn ask(
        &mut self,
        mut confirmed: Confirmed,
        named: Named,
        unconfirmed: Unconfirmed,
        window: &mut Window,
        cx: &mut Context<DeleteSession>,
    ) {
        unconfirmed.forget_in(&mut confirmed.params);
        cx.emit(DeleteEvent::Stays(confirmed.params.session.clone()));
        self.waiting.push_back(Asking {
            questions: unconfirmed.questions(&named.folders).into(),
            named,
            confirmed,
        });
        self.show_next(window, cx);
    }

    fn fail(
        &mut self,
        confirmed: Confirmed,
        named: Named,
        error: &CallError,
        cx: &mut Context<DeleteSession>,
    ) {
        let session = confirmed.params.session.clone();
        eprintln!("tako-app: can't delete the session {session}: {error}");
        let live = self.connection.read(cx).live_sessions().session(&session);
        let arms = live.map(|live| live.info().arms.as_slice());
        let failure = Failure::of(
            error,
            &named.folders,
            arms.unwrap_or_default(),
            env::home_dir().as_deref(),
        );
        let failed = Failed {
            named,
            confirmed,
            failure,
            at: labels::in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            ask_error: None,
            was_listed: self.connection.read(cx).session(&session).is_some(),
        };
        if failed.failure.deleted_nothing() {
            cx.emit(DeleteEvent::Stays(session.clone()));
        }
        self.failed.insert(session.clone(), failed);
        cx.emit(DeleteEvent::Failed(session));
    }

    pub fn show_failure(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<DeleteSession>,
    ) {
        if self.dialog.is_none() && self.failed.contains_key(session) {
            self.show(Content::Failed(session.clone()), window, cx);
        }
    }

    fn show_next(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) {
        if self.dialog.is_none()
            && let Some(asking) = self.waiting.pop_front()
        {
            self.show(Content::Asking(Box::new(asking)), window, cx);
        }
    }

    fn show(&mut self, content: Content, window: &mut Window, cx: &mut Context<DeleteSession>) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.dialog = Some(Open {
            content,
            focus,
            focus_before,
        });
        cx.notify();
    }

    pub fn save_as_a_folder(&mut self, cx: &mut Context<DeleteSession>) {
        if let Some(session) = self.asked_about() {
            cx.emit(DeleteEvent::SaveAsAFolder(session.clone()));
        }
    }

    fn asked_about(&self) -> Option<&SessionId> {
        match &self.dialog.as_ref()?.content {
            Content::Asking(asking) => Some(&asking.confirmed.params.session),
            Content::Failed(_) => None,
        }
    }

    fn saves_what_it_asks_about(&self, cx: &Context<DeleteSession>) -> bool {
        let connection = self.connection.read(cx);
        self.asked_about()
            .is_some_and(|session| connection.saves_a_folder(session))
    }

    pub fn confirm(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) {
        if self.saves_what_it_asks_about(cx) {
            return;
        }
        let Some(Content::Asking(asking)) = self.dialog.as_mut().map(|dialog| &mut dialog.content)
        else {
            return;
        };
        if let Some(question) = asking.questions.pop_front() {
            question.confirms.add_to(&mut asking.confirmed.params);
        }
        if asking.questions.is_empty()
            && let Some(Content::Asking(answered)) = self.close(window, cx)
        {
            self.send(answered.confirmed, answered.named, window, cx);
            self.show_next(window, cx);
        }
        cx.notify();
    }

    pub fn dismiss(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) {
        match self.close(window, cx) {
            Some(Content::Failed(session)) => {
                self.failed.remove(&session);
            }
            Some(Content::Asking(asking)) => {
                let session = asking.confirmed.params.session;
                self.connection.update(cx, |connection, cx| {
                    connection.forget_the_failed_folder_save(&session, cx);
                });
            }
            None => {}
        }
        self.show_next(window, cx);
    }

    pub fn try_again(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) {
        if let Some(Content::Failed(session)) = self.close(window, cx)
            && let Some(failed) = self.failed.remove(&session)
        {
            self.send(failed.confirmed, failed.named, window, cx);
        }
        self.show_next(window, cx);
    }

    pub fn ask_an_agent(&mut self, cx: &mut Context<DeleteSession>) {
        if let Some((session, failed)) = self.shown_failure() {
            cx.emit(DeleteEvent::AskAnAgent {
                source: failed.failure.source(session),
                shown: failed.failure.to_ask_about(failed.at.clone()),
            });
        }
    }

    pub fn asked(
        &mut self,
        source: &ErrorSource,
        window: &mut Window,
        cx: &mut Context<DeleteSession>,
    ) {
        if self.shows_failure_of(source) {
            self.close(window, cx);
            self.show_next(window, cx);
        }
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<DeleteSession>,
    ) {
        for (session, failed) in &mut self.failed {
            failed.ask_error = error
                .filter(|(source, _)| is_the_delete_of(session, source))
                .map(|(_, error)| error.clone());
        }
        cx.notify();
    }

    fn shown_failure(&self) -> Option<(&SessionId, &Failed)> {
        match &self.dialog.as_ref()?.content {
            Content::Asking(_) => None,
            Content::Failed(session) => self.failed.get_key_value(session),
        }
    }

    fn shows_failure_of(&self, source: &ErrorSource) -> bool {
        self.shown_failure()
            .is_some_and(|(session, _)| is_the_delete_of(session, source))
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) -> Option<Content> {
        let dialog = self.dialog.take()?;
        if dialog.focus.contains_focused(window, cx)
            && let Some(before) = &dialog.focus_before
        {
            before.focus(window, cx);
        }
        cx.notify();
        Some(dialog.content)
    }

    fn forget_gone_sessions(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) {
        let connection = self.connection.read(cx);
        self.failed.retain(|session, failed| {
            let is_listed = connection.session(session).is_some();
            let is_gone = failed.was_listed && !is_listed;
            failed.was_listed |= is_listed;
            !is_gone
        });
        let shows_a_gone_one = self.dialog.as_ref().is_some_and(|open| {
            matches!(&open.content, Content::Failed(session) if !self.failed.contains_key(session))
        });
        if shows_a_gone_one || self.asks_about_a_saved_folder(cx) {
            self.close(window, cx);
            self.show_next(window, cx);
        }
    }

    fn asks_about_a_saved_folder(&self, cx: &Context<DeleteSession>) -> bool {
        let Some(Open {
            content: Content::Asking(asking),
            ..
        }) = &self.dialog
        else {
            return false;
        };
        let asks_about_files =
            |question: &Question| question.kind == QuestionKind::LoseScratchFiles;
        let connection = self.connection.read(cx);
        let session = &asking.confirmed.params.session;
        let live = connection.live_sessions().session(session);
        asking.questions.front().is_some_and(asks_about_files)
            && live.is_some_and(|live| live.info().scratch.is_none())
    }

    pub fn close_notice(&mut self, cx: &mut Context<DeleteSession>) {
        self.kept.clear();
        cx.notify();
    }
}

fn is_the_delete_of(session: &SessionId, source: &ErrorSource) -> bool {
    matches!(source, ErrorSource::Delete { session: failed, .. } if failed == session)
}

impl Render for DeleteSession {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DeleteSession>) -> impl IntoElement {
        let dialog = self.dialog.as_ref().and_then(|open| {
            let dialog = match &open.content {
                Content::Asking(asking) => {
                    let question = asking.questions.front()?;
                    let session = &asking.confirmed.params.session;
                    let connection = self.connection.read(cx);
                    let save = SaveInstead {
                        is_free: connection.can_save_as_a_folder(session),
                        runs: connection.saves_a_folder(session),
                        failed: connection.failed_folder_save(session).map(str::to_string),
                    };
                    question_body::dialog(&asking.named.title, question, &save, cx)
                }
                Content::Failed(session) => failure_body::dialog(self.failed.get(session)?, cx),
            };
            Some(dialog.render(&open.focus, cx))
        });
        let notice = (!self.kept.is_empty()).then(|| notice::render(&self.kept, cx));
        div().absolute().inset_0().children(notice).children(dialog)
    }
}
