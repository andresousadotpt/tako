use gpui::{
    AnyElement, Context, InteractiveElement, SharedString, StatefulInteractiveElement, Styled,
    Window, px,
};

use super::labels;
use super::step::Neighbor;
use crate::editor::labels::NEXT_PROBLEM;
use crate::editor::language_server::hover::beside;
use crate::editor::language_server::labels::QUICK_FIXES_KEYS;
use crate::editor::view::EditorView;
use crate::parts::hover_card::{main_action, other_action};
use crate::parts::problem_card::problem_card;

const FROM_THE_LINE: f32 = 3.;
const WIDTH: f32 = 400.;
const WIDTH_IN_THE_RIGHT_PANE: f32 = 340.;

impl EditorView {
    pub(in crate::editor::language_server) fn shows_a_problem_card(&self) -> bool {
        let at = self.language.problems.at.as_ref();
        at.is_some_and(|at| at.has_a_card && self.shows(&at.file))
    }

    pub(in crate::editor::language_server) fn close_the_problem_card(
        &mut self,
        cx: &mut Context<EditorView>,
    ) {
        if let Some(at) = &mut self.language.problems.at {
            at.has_a_card = false;
            cx.notify();
        }
    }

    pub(in crate::editor) fn render_problem_card(
        &self,
        window: &Window,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let is_covered =
            self.menu.is_some() || self.language.card.is_some() || self.compares_the_shown_file();
        if is_covered || !self.shows_a_problem_card() {
            return None;
        }
        let at = self.language.problems.at.as_ref()?;
        let text = self.shown_file()?.text.read(cx);
        let caret = text.range_to_bounds(&(at.caret..at.caret))?;
        let width = if self.is_expanded() {
            WIDTH
        } else {
            WIDTH_IN_THE_RIGHT_PANE
        };
        let fixes = main_action(QUICK_FIXES_KEYS, labels::QUICK_FIXES, cx)
            .debug_selector(|| "quick-fixes".to_string())
            .on_click(cx.listener(|view, _, _, cx| view.show_fixes(cx)));
        let next = other_action("F8", NEXT_PROBLEM, cx)
            .debug_selector(|| "next-problem".to_string())
            .on_click(cx.listener(|view, _, window, cx| {
                view.step_to_a_problem(Neighbor::Next, window, cx);
            }));
        let code = labels::code_of(&at.file.path, &at.problem).map(SharedString::from);
        let card = problem_card(
            at.problem.severity,
            at.problem.message.clone().into(),
            code,
            [fixes, next],
            cx,
        )
        .debug_selector(|| "problem-card".to_string())
        .w(px(width))
        .occlude();
        Some(beside(caret, px(FROM_THE_LINE), card, window))
    }

    #[cfg(test)]
    pub fn problem_card_text(&self) -> Option<String> {
        let at = self.language.problems.at.as_ref()?;
        self.shows_a_problem_card()
            .then(|| at.problem.message.clone())
    }
}
