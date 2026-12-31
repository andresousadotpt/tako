use std::ops::Range;

use gpui::{Context, Entity, Pixels, Point, Window};
use tako_app::transcript::Entry;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::{SessionView, Target};
use crate::keep_rule::selection_menu::{KeepThis, Selected, SelectionMenu};
use crate::keep_rule::{KeepRule, Line, Under, repos_that_keep_rules};
use crate::task_rows::TaskRow;

impl SessionView {
    #[cfg(test)]
    pub fn keep_rule(&self) -> &Entity<KeepRule> {
        &self.keep_rule
    }

    pub fn keep_rule_under(&self, line: &Line, cx: &gpui::App) -> Option<Entity<KeepRule>> {
        let own = self.line_of_the_card(cx)?;
        (own == *line).then(|| self.keep_rule.clone())
    }

    fn line_of_the_card(&self, cx: &gpui::App) -> Option<Line> {
        match self.keep_rule.read(cx).under(self.session.as_ref()?)? {
            Under::Line(line) => Some(line.clone()),
            Under::Prompt(prompt) => self.line_of_the_prompt(prompt, cx),
        }
    }

    fn line_of_the_prompt(&self, prompt: &str, cx: &gpui::App) -> Option<Line> {
        let is_yours = |text: &String| text.trim() == prompt.trim();
        let task = self.task_rows(cx);
        let is_the_task = |row: &TaskRow| matches!(row, TaskRow::Prompt(text) if is_yours(text));
        if task.first.iter().any(is_the_task) {
            return Some(Line::TaskPrompt);
        }
        let Target::Arm(arm) = self.target(cx) else {
            return None;
        };
        let transcript = self.live(cx)?.arm(&arm)?.transcript();
        let said_last = |entry: &Entry| matches!(entry, Entry::You(text) if is_yours(text));
        let place = transcript.entries().iter().rposition(said_last)?;
        Some(Line::Entry(arm, place))
    }

    pub(super) fn look_for_a_rule(
        &mut self,
        session: &SessionId,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.keep_rule.update(cx, |keep, cx| {
            keep.look_in(session.clone(), prompt, window, cx)
        });
    }

    pub(super) fn remeasure_the_card(&mut self, cx: &mut Context<SessionView>) {
        let now = self.line_of_the_card(cx).map(|line| self.row_of(&line));
        let before = std::mem::replace(&mut self.rows_of_the_card, now.clone());
        self.scroller.update(cx, |scroller, cx| {
            for rows in [before, now].into_iter().flatten() {
                scroller.remeasure_items(rows, cx);
            }
        });
        cx.notify();
    }

    pub(super) fn remeasure_the_line(&mut self, line: &Line, cx: &mut Context<SessionView>) {
        let row = self.row_of(line);
        self.scroller
            .update(cx, |scroller, cx| scroller.remeasure_items(row, cx));
    }

    fn row_of(&self, line: &Line) -> Range<usize> {
        let shown = self.shown.as_ref();
        let first = shown.map_or(0, |shown| shown.task_rows.first.len());
        match line {
            Line::TaskPrompt => 0..first,
            Line::Entry(_, index) => first + index..first + index + 1,
        }
    }

    pub fn right_clicked(
        &mut self,
        selected: String,
        line: Line,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let text = selected.trim().to_string();
        if text.is_empty() {
            return;
        }
        let repo = self.repo_to_keep_in(&line, cx);
        let selected = Selected { text, line, repo };
        self.selection_menu
            .update(cx, |menu, cx| menu.open(selected, position, window, cx));
    }

    fn repo_to_keep_in(&self, line: &Line, cx: &gpui::App) -> Option<RepoId> {
        let live = self.live(cx)?;
        let repos = repos_that_keep_rules(live.info());
        let of_the_arm = match line {
            Line::Entry(arm, _) => live.arm_info(arm).map(|info| &info.repo),
            Line::TaskPrompt => None,
        };
        let own = repos.iter().find(|repo| of_the_arm == Some(*repo));
        own.or(repos.first()).cloned()
    }

    pub(super) fn keep_this(
        &mut self,
        _: &Entity<SelectionMenu>,
        KeepThis(selected): &KeepThis,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let Selected { text, line, repo } = selected.clone();
        let (Some(session), Some(repo)) = (self.session.clone(), repo) else {
            return;
        };
        self.keep_rule.update(cx, |keep, cx| {
            keep.ask(session, Under::Line(line), text, repo, window, cx)
        });
    }
}
