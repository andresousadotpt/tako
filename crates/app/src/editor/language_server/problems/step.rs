use std::path::{Path, PathBuf};

use gpui::{App, Context, Window};
use tako_protocol::language_server::{Problem, Severity, TextPlace};

use super::labels;
use super::rows::ProblemRows;
use crate::editor::language_server::places::place_at;
use crate::editor::language_server::status::ServerNote;
use crate::editor::open_files::FileKey;
use crate::editor::view::{EditorView, Target, TargetKind};
use crate::parts::status_line::StatusTone;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neighbor {
    Next,
    Previous,
}

#[derive(Clone)]
pub struct ProblemTarget {
    number: usize,
    problem: Problem,
}

pub struct AtProblem {
    pub file: FileKey,
    pub problem: Problem,
    pub has_a_card: bool,
    number: usize,
    pub caret: usize,
}

const START: TextPlace = TextPlace { line: 0, column: 0 };
const END: TextPlace = TextPlace {
    line: u32::MAX,
    column: u32::MAX,
};

impl AtProblem {
    pub fn found_in(self, rows: &ProblemRows) -> Option<AtProblem> {
        let number = rows.number_of(&self.file.path, &self.problem, self.number)?;
        Some(AtProblem { number, ..self })
    }
}

impl EditorView {
    pub fn step_to_a_problem(
        &mut self,
        neighbor: Neighbor,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if self.compares_the_shown_file() {
            return;
        }
        self.refresh_the_problems(cx);
        if let Some(number) = self.problem_in(neighbor, cx) {
            self.go_to_problem(number, window, cx);
        }
    }

    fn problem_in(&self, neighbor: Neighbor, cx: &App) -> Option<usize> {
        let problems = &self.language.problems;
        let all = problems.rows.count().all;
        if let Some(at) = &problems.at {
            return Some(match neighbor {
                Neighbor::Next => (at.number + 1) % all,
                Neighbor::Previous => (at.number + all - 1) % all,
            });
        }
        match neighbor {
            Neighbor::Next => {
                let (file, caret) = self.where_you_are(END, cx)?;
                problems.rows.first_from(&file, caret)
            }
            Neighbor::Previous => {
                let (file, caret) = self.where_you_are(START, cx)?;
                problems.rows.last_before(&file, caret)
            }
        }
    }

    pub(super) fn problem_you_are_near(&self, cx: &App) -> Option<usize> {
        let at = self.language.problems.at.as_ref();
        at.map(|at| at.number)
            .or_else(|| self.problem_in(Neighbor::Next, cx))
    }

    fn where_you_are(&self, with_no_text: TextPlace, cx: &App) -> Option<(PathBuf, TextPlace)> {
        let Some(file) = self.shown_file() else {
            let path = self.path_that_cant_open()?;
            return Some((path.to_path_buf(), with_no_text));
        };
        let state = file.text.read(cx);
        let caret = place_at(state.text(), state.cursor());
        Some((file.key.path.clone(), caret))
    }

    pub(super) fn go_to_problem(
        &mut self,
        number: usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.language.problems.pick(number);
        let found = self.language.problems.rows.problem(number);
        let Some((file, problem)) = found else {
            return;
        };
        let path = file.path.clone();
        let problem = problem.clone();
        let target = Target {
            at: Some(problem.start),
            kind: TargetKind::Problem(Box::new(ProblemTarget { number, problem })),
        };
        self.open_or_stay(&path, target, window, cx);
        cx.notify();
    }

    pub(in crate::editor) fn arrived_at_a_problem(
        &mut self,
        target: ProblemTarget,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.close_hover_card(cx);
        self.refresh_the_problems(cx);
        let Some(file) = self.shown_file() else {
            return;
        };
        let at = AtProblem {
            file: file.key.clone(),
            caret: file.text.read(cx).cursor(),
            has_a_card: true,
            number: target.number,
            problem: target.problem,
        };
        let problems = &mut self.language.problems;
        problems.at = at.found_in(&problems.rows);
        cx.on_next_frame(window, |_, _, cx| cx.notify());
        cx.notify();
    }

    pub(in crate::editor::language_server) fn leave_a_problem_you_moved_from(&mut self, cx: &App) {
        let is_still_there = self.language.problems.at.as_ref().is_none_or(|at| {
            self.shows(&at.file)
                && self
                    .shown_file()
                    .is_some_and(|file| file.text.read(cx).cursor() == at.caret)
        });
        if !is_still_there {
            self.language.problems.at = None;
        }
    }

    pub(in crate::editor::language_server) fn leave_a_problem_in(&mut self, file: &Path) {
        let problems = &mut self.language.problems;
        problems.at.take_if(|at| at.file.path == file);
    }

    pub(in crate::editor::language_server) fn which_problem(&self) -> Option<ServerNote> {
        let problems = &self.language.problems;
        let at = problems.at.as_ref()?;
        let text = labels::which_of(at.number, problems.rows.count().all);
        let tone = match at.problem.severity {
            Severity::Error => StatusTone::Bad,
            Severity::Warning => StatusTone::Warning,
            Severity::Info | Severity::Hint => StatusTone::Plain,
        };
        Some(
            ServerNote::plain(text)
                .toned(tone)
                .that_opens_the_problems(),
        )
    }
}
