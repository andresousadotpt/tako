use std::path::PathBuf;

use gpui::{
    App, AppContext, Context, Div, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Task, Window, div, px,
};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use tako_protocol::session::SessionInfo;
use tako_protocol::types::SessionId;

use crate::activity::StepsDone;
use crate::connection::Connection;
use crate::labels::{self, push};
use crate::link_state::LinkState;
use crate::parts::hidden_characters::hidden_characters_note;
use crate::pull_requests::flow::PushFlow;
use crate::pull_requests::summary_check::CheckShown;
use crate::pull_requests::summary_check_view::{filled_rows, summary_check, underlines};
use crate::pull_requests::{has_prs_to_open, what_you_can_push};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FEWEST_LINES: usize = 4;
const MOST_LINES: usize = 16;
const LINE: f32 = 21.;

pub struct SummaryView {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    text: Entity<TextareaState>,
    text_of: Option<SessionId>,
    was_off: bool,
    asked: Option<Version>,
    asking: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    generation: u64,
    worktrees: Vec<(PathBuf, u64)>,
}

impl SummaryView {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<SummaryView>,
    ) -> SummaryView {
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(FEWEST_LINES, MOST_LINES));
        let subscriptions = [
            cx.observe(&connection, |view, _, cx| {
                view.read_the_draft(cx);
                cx.notify();
            }),
            cx.subscribe(&text, |view, _, event: &InputEvent, cx| match event {
                InputEvent::Change => view.typed(cx),
                InputEvent::Blur => cx.notify(),
                _ => {}
            }),
        ];
        SummaryView {
            connection,
            session: None,
            text,
            text_of: None,
            was_off: false,
            asked: None,
            asking: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<SummaryView>) {
        if self.session == session {
            return;
        }
        self.session = session;
        self.asked = None;
        self.asking = None;
        self.read_the_draft(cx);
        cx.notify();
    }

    fn flow<'a>(&self, cx: &'a App) -> Option<&'a PushFlow> {
        self.connection.read(cx).push_flow(self.session.as_ref()?)
    }

    #[cfg(test)]
    pub fn text(&self, cx: &App) -> String {
        self.text.read(cx).value().to_string()
    }

    pub fn is_shown(&self, cx: &App) -> bool {
        self.is_true_of_the_session(has_prs_to_open, cx)
    }

    pub fn can_push(&self, cx: &App) -> bool {
        self.is_true_of_the_session(|flow, info| what_you_can_push(flow, info).is_some(), cx)
    }

    fn is_true_of_the_session(
        &self,
        test: impl FnOnce(&PushFlow, &SessionInfo) -> bool,
        cx: &App,
    ) -> bool {
        let live = self.session.as_ref().and_then(|session| {
            let live = self.connection.read(cx).live_sessions();
            live.session(session)
        });
        match (self.flow(cx), live) {
            (Some(flow), Some(live)) => test(flow, live.info()),
            _ => false,
        }
    }

    fn typed(&mut self, cx: &mut Context<SummaryView>) {
        let Some(session) = self.text_of.clone() else {
            return;
        };
        let text = self.text.read(cx).value().to_string();
        let drafted = self.drafted(cx);
        if self.session.as_ref() == Some(&session) && drafted.is_some_and(|known| known != text) {
            self.connection.update(cx, |connection, cx| {
                connection.type_the_summary(session, text, cx);
            });
        }
        cx.notify();
    }

    fn drafted(&self, cx: &App) -> Option<String> {
        Some(self.flow(cx)?.draft()?.summary)
    }

    fn sync_text(&mut self, window: &mut Window, cx: &mut Context<SummaryView>) {
        let Some(drafted) = self.drafted(cx) else {
            return;
        };
        let is_another = self.text_of != self.session;
        let text = self.text.read(cx);
        let is_typing = text.focus_handle(cx).is_focused(window);
        let is_old = text.value().as_ref() != drafted;
        self.text_of.clone_from(&self.session);
        if is_old && (is_another || !is_typing) {
            self.text
                .update(cx, |text, cx| text.set_value(drafted, window, cx));
        }
    }

    pub fn check(&self, cx: &mut Context<SummaryView>) {
        if let Some(session) = self.session.clone() {
            self.connection.update(cx, |connection, cx| {
                connection.check_the_summary(session, cx).detach();
            });
        }
    }

    pub fn stop_the_check(&self, cx: &mut Context<SummaryView>) {
        if let Some(session) = self.session.clone() {
            self.connection.update(cx, |connection, cx| {
                connection.stop_the_summary_check(session, cx);
            });
        }
    }

    pub fn take(&mut self, summary: String, window: &mut Window, cx: &mut Context<SummaryView>) {
        self.text
            .update(cx, |text, cx| text.replace_all(summary, window, cx));
        self.typed(cx);
    }

    fn version(&self, cx: &App) -> Option<Version> {
        let session = self.session.as_ref()?;
        let connection = self.connection.read(cx);
        let live = connection.live_sessions();
        if connection.state() != LinkState::Connected || !live.worktrees_are_listed(session) {
            return None;
        }
        let worktrees = live.worktrees(session);
        Some(Version {
            generation: connection.generation(),
            worktrees: worktrees
                .map(|worktree| (worktree.worktree.clone(), worktree.revision))
                .collect(),
        })
    }

    fn can_read(&self, cx: &App) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        let connection = self.connection.read(cx);
        let Some(live) = connection.live_sessions().session(session) else {
            return false;
        };
        let has_files = || {
            let mut worktrees = connection.live_sessions().worktrees(session);
            worktrees.any(|worktree| !worktree.files.is_empty())
        };
        let flow = connection.push_flow(session);
        let is_at_rest = live.info().arms.iter().all(|arm| !arm.in_turn);
        let is_reviewed = flow.is_some_and(|flow| flow.looked_at().is_some());
        let is_known = flow.is_some_and(|flow| flow.latest().is_some());
        let is_busy = flow.is_some_and(PushFlow::is_busy);
        (is_at_rest || is_reviewed) && !is_busy && (is_known || has_files())
    }

    fn read_the_draft(&mut self, cx: &mut Context<SummaryView>) {
        let (Some(session), Some(version)) = (self.session.clone(), self.version(cx)) else {
            return;
        };
        let has_it = self.asked.as_ref() == Some(&version);
        if has_it || self.asking.is_some() || !self.can_read(cx) {
            return;
        }
        self.asked = Some(version);
        let reading = self.connection.update(cx, |connection, cx| {
            connection.read_pull_requests(session.clone(), cx)
        });
        self.asking = Some(cx.spawn(async move |view, cx| {
            let read = reading.await;
            view.update(cx, |view, cx| {
                view.asking = None;
                if read.is_ok() {
                    view.connection.update(cx, |connection, cx| {
                        connection.send_draft_edits(session, cx).detach();
                    });
                }
                view.read_the_draft(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    fn steps_done(&self, cx: &App) -> Option<Div> {
        let session = self.session.as_ref()?;
        let live = self.connection.read(cx).live_sessions().session(session)?;
        Some(StepsDone::of(live)?.render(cx))
    }
}

impl Render for SummaryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<SummaryView>) -> impl IntoElement {
        self.sync_text(window, cx);
        let is_off = self.connection.read(cx).refuses_every_push();
        let is_busy = self.flow(cx).is_some_and(PushFlow::is_busy);
        if self.was_off != is_off {
            self.was_off = is_off;
            let placeholder = if is_off { push::NEEDS_PROTECTION } else { "" };
            self.text.update(cx, |text, cx| {
                text.set_placeholder(placeholder, window, cx);
            });
        }
        let hidden = hidden_characters_note(
            "summary-hidden-characters".to_string(),
            labels::hidden_characters_in_lines(push::SUMMARY, &self.text.read(cx).value()),
            cx,
        );
        let check = self.flow(cx).filter(|_| !is_off).and_then(PushFlow::check);
        let marked = check.as_ref().map(CheckShown::marked).unwrap_or_default();
        let marked = marked.to_vec();
        self.text.update(cx, |text, cx| {
            text.set_decorations(underlines(&marked, cx), cx);
        });
        let palette = cx.palette();
        let (fill, border, text, radius) = if is_off {
            (palette.subtle, palette.border, palette.muted, 8.)
        } else {
            (palette.raised, palette.border_strong, palette.text, 10.)
        };
        let rows_to_fill = (!marked.is_empty()).then(|| filled_rows(self.text.clone(), marked));
        div()
            .debug_selector(|| "pr-summary".to_string())
            .flex()
            .flex_col()
            .children(self.steps_done(cx))
            .child(
                div()
                    .text_role(TextRole::Heading, cx)
                    .text_size(px(15.))
                    .line_height(px(18.))
                    .text_color(hsla(palette.text))
                    .child(push::WRITE_IT_YOURSELF),
            )
            .child(
                div()
                    .pt_1()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(push::SAY_WHAT_CHANGED),
            )
            .child(
                div()
                    .debug_selector(|| "pr-summary-box".to_string())
                    .mt_4()
                    .px(px(6.))
                    .py(px(8.))
                    .rounded(px(radius))
                    .border_1()
                    .border_color(hsla(border))
                    .bg(hsla(fill))
                    .relative()
                    .children(rows_to_fill)
                    .child(
                        Textarea::new(&self.text)
                            .appearance(false)
                            .readonly(is_off || is_busy)
                            .p_0()
                            .text_role(TextRole::Body, cx)
                            .line_height(px(LINE))
                            .text_color(hsla(text)),
                    ),
            )
            .children(hidden.map(|note| note.pt(px(6.))))
            .children(check.map(|shown| summary_check(shown, !is_busy, cx)))
    }
}
