use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use tako_protocol::types::{RunningCli, RunningTerminal, SessionSummary};
use tako_terminal::visible;

use crate::connection::Connection;
use crate::editor::question::SaveQuestion;
use crate::labels;
use crate::link_state::LinkState;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::dialog_rows;
use crate::parts::question::{QUESTION_WIDTH, QuestionDialog, question_dialog};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::sessions;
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
struct EndingTerminal {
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
            .terminals_a_restart_ends()
            .iter()
            .map(|terminal| terminal_row(ending_terminal(terminal, connection.sessions()), cx));
        let shown = QuestionDialog {
            id: "restart-question",
            width: QUESTION_WIDTH,
            title: labels::RESTART_TAKOD.into(),
            text: what_ends(connection.terminals_a_restart_ends()).into(),
            rows: Some(dialog_rows("terminals-that-end", rows, cx)),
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

fn what_ends(terminals: &[RunningTerminal]) -> String {
    let clis: Vec<&RunningCli> = terminals
        .iter()
        .filter_map(|terminal| terminal.cli.as_ref())
        .collect();
    match clis.as_slice() {
        [] => labels::RESTART_ENDS_SHELLS.to_string(),
        [cli] if terminals.len() == 1 => labels::restart_ends_the_cli_of(&cli.arm),
        _ => labels::RESTART_ENDS_TERMINALS.to_string(),
    }
}

fn ending_terminal(terminal: &RunningTerminal, sessions: &[SessionSummary]) -> EndingTerminal {
    let summary = sessions.iter().find(|one| one.session == terminal.session);
    let sent_title = terminal.session_title.as_deref().map(visible);
    let session = summary.map(sessions::title).or(sent_title);
    let title = terminal.cli.as_ref().map_or_else(
        || terminal.title.clone(),
        |cli| format!("{} · {}", cli.arm, cli.agent_name),
    );
    EndingTerminal {
        badge: badge(terminal, summary),
        title,
        session: session.unwrap_or_else(|| terminal.session.to_string()),
    }
}

fn badge(terminal: &RunningTerminal, summary: Option<&SessionSummary>) -> String {
    let its_cli = terminal.cli.as_ref();
    if let Some(repo) = its_cli.map(|cli| &cli.repo).or(terminal.repo.as_ref()) {
        return repo.0.clone();
    }
    let first_folder = summary.and_then(|summary| summary.folders.first());
    terminal.folder.as_ref().or(first_folder).map_or_else(
        || terminal.session.to_string(),
        |folder| folder.display().to_string(),
    )
}

fn terminal_row(terminal: EndingTerminal, cx: &Context<RestartQuestion>) -> Div {
    let palette = cx.palette();
    div()
        .children(badge_unless_scratch(&terminal.badge, BadgeSize::Medium, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(terminal.title),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(terminal.session),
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

    use tako_protocol::arm::ArmId;
    use tako_protocol::storage::RepoId;
    use tako_protocol::types::{SessionId, SessionState, SessionTitle, TerminalId};

    use super::*;

    fn running(session: &str, folder: Option<&str>) -> RunningTerminal {
        RunningTerminal {
            terminal: TerminalId("t1".to_string()),
            session: SessionId(session.to_string()),
            folder: folder.map(PathBuf::from),
            repo: None,
            cli: None,
            title: "npm run dev".to_string(),
            session_title: None,
        }
    }

    fn sessions() -> Vec<SessionSummary> {
        vec![SessionSummary {
            session: SessionId("1".to_string()),
            title: SessionTitle::default(),
            folders: vec![
                PathBuf::from("/Users/example/repos/api"),
                PathBuf::from("/Users/example/repos/web"),
            ],
            scratch: None,
            state: SessionState::Done,
            waits_for: None,
            pull_requests_ended: None,
        }]
    }

    #[test]
    fn a_shell_shows_its_folder_and_its_session() {
        let web = "/Users/example/repos/web";
        let terminal = ending_terminal(&running("1", Some(web)), &sessions());
        assert_eq!(terminal.badge, web);
        assert_eq!(terminal.title, "npm run dev");
        assert_eq!(terminal.session, "api, web");
    }

    fn running_cli() -> RunningTerminal {
        RunningTerminal {
            cli: Some(RunningCli {
                arm: ArmId("writer".to_string()),
                agent_name: "Claude Code".to_string(),
                repo: RepoId("github.com/acme/api".to_string()),
            }),
            ..running("1", Some("/w/api"))
        }
    }

    #[test]
    fn a_cli_shows_its_arm_its_agent_and_its_repo() {
        let terminal = ending_terminal(&running_cli(), &sessions());
        assert_eq!(terminal.title, "writer · Claude Code");
        assert_eq!(terminal.badge, "github.com/acme/api");
    }

    #[test]
    fn the_question_says_what_ends() {
        let shell = running("1", None);
        assert_eq!(
            what_ends(std::slice::from_ref(&shell)),
            "These shells will end. Arms that work now finish first."
        );
        assert_eq!(
            what_ends(&[running_cli()]),
            "writer's CLI will end. Arms that work in tako finish first."
        );
        assert_eq!(
            what_ends(&[running_cli(), shell]),
            "These terminals will end. Arms that work in tako finish first."
        );
    }

    #[test]
    fn an_app_that_just_started_shows_what_takod_sends() {
        let shell = RunningTerminal {
            repo: Some(RepoId("github.com/acme/api".to_string())),
            session_title: Some("Add retry\u{202e} to sync client".to_string()),
            ..running("1", Some("/Users/example/repos/api"))
        };
        let terminal = ending_terminal(&shell, &[]);
        assert_eq!(terminal.badge, "github.com/acme/api");
        assert_eq!(
            terminal.session,
            visible("Add retry\u{202e} to sync client")
        );
        let terminal = ending_terminal(&shell, &sessions());
        assert_eq!(terminal.session, "api, web");
    }

    #[test]
    fn an_older_takod_sends_no_folder() {
        let terminal = ending_terminal(&running("1", None), &sessions());
        assert_eq!(terminal.badge, "/Users/example/repos/api");
        let unknown = ending_terminal(&running("9", None), &sessions());
        assert_eq!((unknown.badge, unknown.session), ("9".into(), "9".into()));
    }
}
