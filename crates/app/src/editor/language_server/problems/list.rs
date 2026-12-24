use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Context, FocusHandle, KeyDownEvent, Pixels, ScrollStrategy, Size, Window, px, size};
use gpui_component::VirtualListScrollHandle;
use tako_protocol::language_server::Problem;
use tako_protocol::types::SessionId;

use super::Problems;
use super::rows::ProblemRows;
use crate::editor::view::EditorView;
use crate::parts::place_list::{PLACE_ROW, file_row_height};

pub struct ProblemList {
    session: SessionId,
    pub focus: FocusHandle,
    pub scroll: VirtualListScrollHandle,
    pub sizes: Rc<Vec<Size<Pixels>>>,
    pub picked: usize,
    picked_problem: Option<(PathBuf, Problem)>,
}

fn sizes_of(rows: &ProblemRows) -> Rc<Vec<Size<Pixels>>> {
    let heights = (0..rows.len()).map(|row| {
        if rows.is_file(row) {
            file_row_height(row == 0)
        } else {
            PLACE_ROW
        }
    });
    Rc::new(heights.map(|height| size(px(0.), px(height))).collect())
}

impl ProblemList {
    fn pick(&mut self, number: usize, rows: &ProblemRows) {
        self.picked = number;
        let picked = rows.problem(number);
        self.picked_problem = picked.map(|(file, problem)| (file.path.clone(), problem.clone()));
        let row = rows.row_of(number);
        let from = if rows.is_file(row.saturating_sub(1)) {
            row.saturating_sub(1)
        } else {
            row
        };
        self.scroll.scroll_to_item(from, ScrollStrategy::Nearest);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    fn follow(&mut self, rows: &ProblemRows) {
        self.sizes = sizes_of(rows);
        let same = self
            .picked_problem
            .as_ref()
            .and_then(|(file, problem)| rows.number_of(file, problem, self.picked));
        let last = rows.count().all.saturating_sub(1);
        self.picked = same.unwrap_or(self.picked.min(last));
        let picked = rows.problem(self.picked);
        self.picked_problem = picked.map(|(file, problem)| (file.path.clone(), problem.clone()));
    }
}

impl Problems {
    pub(super) fn follow_the_new_rows(&mut self) {
        let session = self.rows_for.session.as_ref();
        let list = self.list.as_mut();
        if let Some(list) = list.filter(|list| Some(&list.session) == session) {
            list.follow(&self.rows);
        }
        self.at = self.at.take().and_then(|at| at.found_in(&self.rows));
    }

    pub(super) fn pick(&mut self, number: usize) {
        if let Some(list) = &mut self.list {
            list.pick(number, &self.rows);
        }
    }

    fn move_by(&mut self, step: isize) {
        let last = self.rows.count().all.saturating_sub(1);
        let picked = self.list.as_ref().map_or(0, |list| list.picked);
        self.pick(picked.saturating_add_signed(step).min(last));
    }
}

impl EditorView {
    pub(in crate::editor) fn open_the_problems(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(session) = self.session().cloned() else {
            return;
        };
        if self.compares_the_shown_file() {
            return;
        }
        self.forget_the_list(cx);
        self.forget_the_calls();
        self.refresh_the_problems(cx);
        let first = self.problem_you_are_near(cx);
        let focus = cx.focus_handle();
        let problems = &mut self.language.problems;
        problems.list = Some(ProblemList {
            session,
            focus: focus.clone(),
            scroll: VirtualListScrollHandle::new(),
            sizes: sizes_of(&problems.rows),
            picked: 0,
            picked_problem: None,
        });
        if let Some(first) = first {
            problems.pick(first);
            self.focus_and_show_the_caret(focus, window, cx);
        }
        cx.notify();
    }

    pub(super) fn shown_problem_list(&self) -> Option<&ProblemList> {
        let list = self.language.problems.list.as_ref()?;
        self.is_in_session(&list.session).then_some(list)
    }

    pub(in crate::editor::language_server) fn shows_the_problem_list(&self) -> bool {
        self.shown_problem_list().is_some()
    }

    pub(in crate::editor::language_server) fn close_the_problems(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.language.problems.list = None;
        self.focus_the_text(window, cx);
        cx.notify();
    }

    pub(in crate::editor) fn forget_the_problem_list(&mut self) {
        self.language.problems.list = None;
    }

    pub(super) fn key_pressed_in_the_problems(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let problems = &mut self.language.problems;
        if problems.rows.count().all == 0 {
            return;
        }
        match event.keystroke.key.as_str() {
            "up" => problems.move_by(-1),
            "down" => problems.move_by(1),
            "enter" => {
                let picked = problems.list.as_ref().map_or(0, |list| list.picked);
                self.go_to_problem(picked, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    #[cfg(test)]
    pub fn problems_text(&self) -> Option<Vec<String>> {
        use super::labels;
        use super::rows::Row;

        let list = self.shown_problem_list()?;
        let rows = &self.language.problems.rows;
        let shown = (0..rows.len()).filter_map(|row| match rows.row(row)? {
            Row::File(file) => Some(format!("{} {}", file.shown_path, file.problems.len())),
            Row::Problem {
                number,
                file,
                problem,
            } => {
                let mark = if list.picked == number { "> " } else { "  " };
                let code = labels::code_of(&file.path, problem).unwrap_or_default();
                let message = labels::first_line(&problem.message);
                let line = problem.start.line + 1;
                Some(
                    format!("{mark}{line} {message} {code}")
                        .trim_end()
                        .to_string(),
                )
            }
        });
        let count = rows.count().all;
        let head = (count > 0).then(|| labels::count_in(count, self.lists_the_whole_repo()));
        Some(head.into_iter().chain(shown).collect())
    }
}
