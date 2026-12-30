use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, SharedString,
    StatefulInteractiveElement, Styled, div,
};
use gpui_component::v_virtual_list;
use tako_protocol::language_server::{Language, LanguageServer, ServerState};

use super::labels;
use super::list::ProblemList;
use super::rows::Row;
use crate::editor::language_server::labels::{
    NO_SERVER_RUNS, WAITING_FOR_TAKOD, line_number, why_it_isnt_ready,
};
use crate::editor::language_server::status::{Act, ServerNote};
use crate::editor::view::EditorView;
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::parts::place_list::{self as part, Head, Message};
use crate::parts::problem_row::{ProblemLine, problem_row};
use tako_protocol::repo_or_folder::RepoOrFolder;

struct WhyNone {
    title: String,
    detail: String,
    act: Option<Act>,
}

impl WhyNone {
    fn because_of(note: ServerNote) -> WhyNone {
        WhyNone {
            title: note.text,
            detail: labels::COME_FROM_THE_SERVER.to_string(),
            act: note.act,
        }
    }

    fn in_checked_files(server: &LanguageServer, own: RepoOrFolder) -> WhyNone {
        let (language, repo_code) = (server.language, server.repo_code);
        let is_rust = language == Language::Rust;
        WhyNone {
            title: labels::none_in((is_rust && repo_code).then_some(own)),
            detail: labels::what_it_checks(language, repo_code, own),
            act: (is_rust && !repo_code).then_some(Act::Change),
        }
    }
}

impl EditorView {
    pub(in crate::editor) fn render_problems(
        &self,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let list = self.shown_problem_list()?;
        let count = self.problem_count().all;
        let all_of = self.lists_all_of();
        let shown_count = (count > 0).then(|| SharedString::from(labels::count_in(count, all_of)));
        let close = part::close_button("close-problems", cx)
            .on_click(cx.listener(|view, _, window, cx| view.close_the_problems(window, cx)));
        let head = part::head(
            Head {
                title: labels::PROBLEMS,
                count: shown_count,
                ..Head::default()
            },
            close,
            cx,
        );
        let body = if count > 0 {
            problem_rows(list, cx)
        } else {
            self.why_there_are_none(cx)
        };
        let shown = part::place_list(head, body, cx)
            .id("problems")
            .debug_selector(|| "problems".to_string())
            .track_focus(&list.focus)
            .on_key_down(cx.listener(|view, event, window, cx| {
                view.key_pressed_in_the_problems(event, window, cx);
            }));
        Some(shown.into_any_element())
    }

    fn why_none(&self, cx: &App) -> WhyNone {
        let Some(file) = self.shown_file().filter(|_| self.shown_link().is_some()) else {
            return WhyNone::because_of(ServerNote::plain(NO_SERVER_RUNS));
        };
        if !self.language.shown.is_connected {
            return WhyNone::because_of(ServerNote::plain(WAITING_FOR_TAKOD));
        }
        match self.shown_server(cx) {
            Some(server) if server.state == ServerState::Running => {
                WhyNone::in_checked_files(server, self.shown_repo_or_folder())
            }
            Some(server) if server.state == ServerState::Starting => WhyNone {
                title: why_it_isnt_ready(server, self.shown_repo_or_folder()),
                detail: labels::SHOW_WHEN_DONE.to_string(),
                act: None,
            },
            Some(server) => WhyNone::because_of(self.note_about(server, file, cx)),
            None => WhyNone::because_of(ServerNote::plain(NO_SERVER_RUNS)),
        }
    }

    fn why_there_are_none(&self, cx: &Context<EditorView>) -> AnyElement {
        let why = self.why_none(cx);
        let act = why.act.map(|act| {
            button("problems-button", act.label(), ButtonKind::Secondary, cx)
                .debug_selector(|| "problems-button".to_string())
                .on_click(cx.listener(move |view, _, window, cx| view.act(act.clone(), window, cx)))
        });
        let message = Message {
            title: why.title.into(),
            detail: why.detail.into(),
            buttons: act.into_iter().collect(),
            error: None,
        };
        part::message(message, cx).into_any_element()
    }

    fn problem_list_row(&self, row: usize, cx: &Context<EditorView>) -> AnyElement {
        let picked = self.shown_problem_list().map(|list| list.picked);
        match self.language.problems.rows.row(row) {
            Some(Row::File(file)) => part::file_row(
                file.badge.as_deref(),
                file.shown_path.clone(),
                file.problems.len(),
                row == 0,
                cx,
            )
            .into_any_element(),
            Some(Row::Problem {
                number,
                file,
                problem,
            }) => {
                let line = ProblemLine {
                    severity: problem.severity,
                    number: line_number(problem.start.line),
                    message: labels::first_line(&problem.message).to_string().into(),
                    code: labels::code_of(&file.path, problem).map(SharedString::from),
                    is_picked: picked == Some(number),
                };
                problem_row(line, cx)
                    .id(("problem-row", number))
                    .button_named(labels::first_line(&problem.message).to_string())
                    .debug_selector(move || format!("problem-row-{number}"))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.go_to_problem(number, window, cx);
                    }))
                    .into_any_element()
            }
            None => div().into_any_element(),
        }
    }

    #[cfg(test)]
    pub fn why_no_problems(&self, cx: &App) -> [String; 3] {
        let why = self.why_none(cx);
        let button = why.act.map(|act| act.label().to_string());
        [
            why.title,
            why.detail.to_string(),
            button.unwrap_or_default(),
        ]
    }
}

fn problem_rows(list: &ProblemList, cx: &Context<EditorView>) -> AnyElement {
    let rows = v_virtual_list(
        cx.entity(),
        "problem-rows",
        Rc::clone(&list.sizes),
        |view, rows: Range<usize>, _, cx| rows.map(|row| view.problem_list_row(row, cx)).collect(),
    )
    .track_scroll(&list.scroll)
    .size_full();
    part::scrolling_rows(rows, &list.scroll, cx).into_any_element()
}
