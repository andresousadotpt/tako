use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use tako_protocol::types::{RunningTerminal, SessionSummary};

use crate::connection::Connection;
use crate::editor::question::SaveQuestion;
use crate::labels;
use crate::link_state::LinkState;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::dialog_rows;
use crate::parts::question::{QuestionDialog, question_dialog};
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::sessions::title_of;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

struct Asking {
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

pub struct RestartQuestion {
    connection: Entity<Connection>,
    save_question: Entity<SaveQuestion>,
    asking: Option<Asking>,
    _subscriptions: [Subscription; 2],
}

impl Asking {
    fn give_the_focus_back(self, window: &mut Window, cx: &mut Context<RestartQuestion>) {
        if self.focus.is_focused(window)
            && let Some(before) = self.focus_before
        {
            before.focus(window, cx);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EndingShell {
    badge: String,
    title: String,
    session: String,
}

impl RestartQuestion {
    pub fn new(
        connection: Entity<Connection>,
        save_question: Entity<SaveQuestion>,
        window: &mut Window,
        cx: &mut Context<RestartQuestion>,
    ) -> RestartQuestion {
        let subscriptions = [
            cx.observe_in(&connection, window, |question, _, window, cx| {
                question.follow_the_link(window, cx)
            }),
            cx.observe_in(&save_question, window, |question, _, window, cx| {
                question.follow_the_link(window, cx)
            }),
        ];
        let mut question = RestartQuestion {
            connection,
            save_question,
            asking: None,
            _subscriptions: subscriptions,
        };
        question.follow_the_link(window, cx);
        question
    }

    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    fn follow_the_link(&mut self, window: &mut Window, cx: &mut Context<RestartQuestion>) {
        let waits = self.connection.read(cx).state() == LinkState::WaitingForRestartAnswer;
        let can_ask = !self.save_question.read(cx).is_asking();
        if waits && can_ask && self.asking.is_none() {
            let focus = cx.focus_handle();
            let focus_before = window.focused(cx);
            focus.focus(window, cx);
            self.asking = Some(Asking {
                focus,
                focus_before,
            });
        } else if !waits && let Some(asking) = self.asking.take() {
            asking.give_the_focus_back(window, cx);
        }
        cx.notify();
    }

    fn restart(&mut self, cx: &mut Context<RestartQuestion>) {
        self.connection
            .update(cx, |connection, cx| connection.restart(cx));
    }

    fn not_now(&mut self, cx: &mut Context<RestartQuestion>) {
        self.connection
            .update(cx, |connection, cx| connection.postpone_restart(cx));
    }

    fn question(
        &self,
        asking: &Asking,
        window: &Window,
        cx: &Context<RestartQuestion>,
    ) -> AnyElement {
        let connection = self.connection.read(cx);
        let rows = connection
            .shells_a_restart_ends()
            .iter()
            .map(|terminal| shell_row(ending_shell(terminal, connection.sessions()), cx));
        let shown = QuestionDialog {
            id: "restart-question",
            title: labels::RESTART_TAKOD.into(),
            text: labels::RESTART_ENDS_SHELLS.into(),
            rows: Some(dialog_rows("shells-that-end", rows, cx)),
            buttons: vec![
                button(
                    "restart-not-now",
                    labels::NOT_NOW,
                    ButtonKind::Secondary,
                    cx,
                )
                .debug_selector(|| "restart-not-now".to_string())
                .on_click(cx.listener(|question, _, _, cx| question.not_now(cx))),
                button("restart-now", labels::RESTART, ButtonKind::Primary, cx)
                    .debug_selector(|| "restart-now".to_string())
                    .on_click(cx.listener(|question, _, _, cx| question.restart(cx))),
            ],
        };
        let question = cx.weak_entity();
        let on_escape = move |_: &mut Window, cx: &mut gpui::App| {
            question
                .update(cx, |question, cx| question.not_now(cx))
                .ok();
        };
        question_dialog(shown, &asking.focus, on_escape, window, cx)
    }
}

fn ending_shell(terminal: &RunningTerminal, sessions: &[SessionSummary]) -> EndingShell {
    let first_folder = || {
        let summary = sessions
            .iter()
            .find(|one| one.session == terminal.session)?;
        summary.folders.first().cloned()
    };
    let folder = terminal.folder.clone().or_else(first_folder);
    EndingShell {
        badge: folder.map_or_else(
            || terminal.session.to_string(),
            |folder| folder.display().to_string(),
        ),
        title: terminal.title.clone(),
        session: title_of(&terminal.session, sessions),
    }
}

fn shell_row(shell: EndingShell, cx: &Context<RestartQuestion>) -> Div {
    let palette = cx.palette();
    div()
        .child(repo_badge(&shell.badge, BadgeSize::Medium, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(shell.title),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(shell.session),
        )
}

impl Render for RestartQuestion {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<RestartQuestion>,
    ) -> impl IntoElement {
        let question = self
            .asking
            .as_ref()
            .map(|asking| self.question(asking, window, cx));
        div().absolute().children(question)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::types::{SessionId, SessionState, TerminalId};

    use super::*;

    fn running(session: &str, folder: Option<&str>) -> RunningTerminal {
        RunningTerminal {
            terminal: TerminalId("t1".to_string()),
            session: SessionId(session.to_string()),
            folder: folder.map(PathBuf::from),
            cli: None,
            title: "npm run dev".to_string(),
        }
    }

    fn sessions() -> Vec<SessionSummary> {
        vec![SessionSummary {
            session: SessionId("1".to_string()),
            folders: vec![
                PathBuf::from("/Users/example/repos/api"),
                PathBuf::from("/Users/example/repos/web"),
            ],
            state: SessionState::Done,
            waits_for: None,
        }]
    }

    #[test]
    fn a_shell_shows_its_folder_and_its_session() {
        let web = "/Users/example/repos/web";
        let shell = ending_shell(&running("1", Some(web)), &sessions());
        assert_eq!(shell.badge, web);
        assert_eq!(shell.title, "npm run dev");
        assert_eq!(shell.session, "api, web");
    }

    #[test]
    fn an_older_takod_sends_no_folder() {
        let shell = ending_shell(&running("1", None), &sessions());
        assert_eq!(shell.badge, "/Users/example/repos/api");
        let unknown = ending_shell(&running("9", None), &sessions());
        assert_eq!((unknown.badge, unknown.session), ("9".into(), "9".into()));
    }
}
