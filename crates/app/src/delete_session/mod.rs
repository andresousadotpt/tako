mod dialog;
mod notice;
pub mod question;

use std::collections::{BTreeSet, VecDeque};
use std::env;

use gpui::{
    Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled, Window,
    div,
};
use gpui_kit_assets::IconName;
use tako_protocol::session::{
    ArmState, SessionDeleteParams, SessionDeleteResult, UncommittedChangesData,
};
use tako_protocol::types::{SessionId, SessionState};
use tako_protocol::{CallError, code};

use self::question::{KeptLine, Question, RepoFolders, kept_lines, questions, title};
use crate::actions::DeleteShownSession;
use crate::connection::Connection;
use crate::palette::registry::{PaletteAction, When};
use crate::sessions;

pub const PALETTE_ACTIONS: &[PaletteAction] = &[PaletteAction {
    name: question::DELETE_SESSION,
    keywords: &["remove"],
    icon: IconName::Trash,
    when: When::NoArmWorks,
    action: || Box::new(DeleteShownSession),
}];

pub struct SessionDeleted(pub SessionId);

impl EventEmitter<SessionDeleted> for DeleteSession {}

#[derive(Clone)]
struct Named {
    title: String,
    folders: RepoFolders,
}

pub struct Asking {
    named: Named,
    questions: VecDeque<Question>,
    confirmed: SessionDeleteParams,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

impl Asking {
    fn title(&self) -> String {
        title(&self.named.title)
    }
}

pub struct DeleteSession {
    connection: Entity<Connection>,
    asking: Option<Asking>,
    deleting: BTreeSet<SessionId>,
    kept: Vec<KeptLine>,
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

fn nothing_confirmed(session: SessionId) -> SessionDeleteParams {
    SessionDeleteParams {
        session,
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    }
}

impl DeleteSession {
    pub fn new(connection: Entity<Connection>) -> DeleteSession {
        DeleteSession {
            connection,
            asking: None,
            deleting: BTreeSet::new(),
            kept: Vec::new(),
        }
    }

    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    #[cfg(test)]
    pub fn question(&self) -> Option<&Question> {
        self.asking.as_ref()?.questions.front()
    }

    #[cfg(test)]
    pub fn kept(&self) -> &[KeptLine] {
        &self.kept
    }

    pub fn start(&mut self, session: SessionId, window: &Window, cx: &mut Context<DeleteSession>) {
        if self.asking.is_some() || !self.deleting.insert(session.clone()) {
            return;
        }
        let loading = self.connection.update(cx, |connection, cx| {
            connection.load_session(session.clone(), cx)
        });
        cx.spawn_in(window, async move |this, cx| {
            let _ = loading.await;
            this.update_in(cx, |delete, window, cx| {
                let named = delete.named(&session, cx);
                delete.send(nothing_confirmed(session), named, window, cx);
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

    fn send(
        &mut self,
        params: SessionDeleteParams,
        named: Named,
        window: &Window,
        cx: &mut Context<DeleteSession>,
    ) {
        let session = params.session.clone();
        self.deleting.insert(session.clone());
        let sending = self
            .connection
            .update(cx, |connection, cx| connection.delete_session(params, cx));
        cx.spawn_in(window, async move |this, cx| {
            let answer = sending.await;
            this.update_in(cx, |delete, window, cx| {
                delete.answered(session, named, answer, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn answered(
        &mut self,
        session: SessionId,
        named: Named,
        answer: Result<SessionDeleteResult, CallError>,
        window: &mut Window,
        cx: &mut Context<DeleteSession>,
    ) {
        self.deleting.remove(&session);
        match answer {
            Ok(deleted) => {
                let kept = kept_lines(&named.title, &deleted.kept_branches, &named.folders);
                if !kept.is_empty() {
                    self.kept = kept;
                }
                cx.emit(SessionDeleted(session));
            }
            Err(error) => match lost_work(&error) {
                Some(lost) => self.ask(session, named, lost, window, cx),
                None => eprintln!("tako-app: can't delete the session {session}: {error}"),
            },
        }
        cx.notify();
    }

    fn ask(
        &mut self,
        session: SessionId,
        named: Named,
        lost: UncommittedChangesData,
        window: &mut Window,
        cx: &mut Context<DeleteSession>,
    ) {
        if self.asking.is_some() {
            return;
        }
        let questions = questions(lost, &named.folders, env::home_dir().as_deref());
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.asking = Some(Asking {
            named,
            questions: questions.into(),
            confirmed: nothing_confirmed(session),
            focus,
            focus_before,
        });
    }

    pub fn confirm(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) {
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        if let Some(question) = asking.questions.pop_front() {
            question.confirms.add_to(&mut asking.confirmed);
        }
        if asking.questions.is_empty()
            && let Some(answered) = self.close(window, cx)
        {
            self.send(answered.confirmed, answered.named, window, cx);
        }
        cx.notify();
    }

    pub fn keep(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) {
        self.close(window, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<DeleteSession>) -> Option<Asking> {
        let asking = self.asking.take()?;
        if let Some(before) = &asking.focus_before {
            before.focus(window, cx);
        }
        Some(asking)
    }

    pub fn close_notice(&mut self, cx: &mut Context<DeleteSession>) {
        self.kept.clear();
        cx.notify();
    }
}

fn lost_work(error: &CallError) -> Option<UncommittedChangesData> {
    let CallError::Rpc(error) = error else {
        return None;
    };
    if error.code != code::UNCOMMITTED_CHANGES {
        return None;
    }
    let lost: UncommittedChangesData = error.data_as()?;
    let has_work = !lost.worktrees.is_empty() || !lost.gone.is_empty();
    has_work.then_some(lost)
}

impl Render for DeleteSession {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DeleteSession>) -> impl IntoElement {
        let question = self
            .asking
            .as_ref()
            .and_then(|asking| Some(dialog::render(asking, asking.questions.front()?, cx)));
        let notice = (!self.kept.is_empty()).then(|| notice::render(&self.kept, cx));
        div()
            .absolute()
            .inset_0()
            .children(notice)
            .children(question)
    }
}
