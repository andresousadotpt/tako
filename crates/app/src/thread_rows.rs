use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, WeakEntity, div, px};

use crate::session_view::SessionView;
use crate::task_rows::{TaskRow, TaskRows};
use crate::transcript_view::{ROW_GAP, Rows, named_line, you};

pub struct ThreadRows {
    pub view: WeakEntity<SessionView>,
    pub task: TaskRows,
    pub arm: Option<Rows>,
    pub arm_rows: usize,
}

impl ThreadRows {
    pub fn render(&self, place: usize, cx: &mut App) -> AnyElement {
        let gap = if place == 0 { px(0.) } else { self.task.gap() };
        if let Some(row) = self.task.first.get(place) {
            return div()
                .pt(gap)
                .children(self.task_row(row, cx))
                .into_any_element();
        }
        let index = place - self.task.first.len();
        if let Some(row) = index
            .checked_sub(self.arm_rows)
            .and_then(|last| self.task.last.get(last))
        {
            return div()
                .pt(ROW_GAP)
                .children(self.task_row(row, cx))
                .into_any_element();
        }
        let arm_row = self.arm.as_ref().map(|rows| rows.render(index, cx));
        if index > 0 {
            return arm_row.unwrap_or_else(|| div().into_any_element());
        }
        div().pt(gap).children(arm_row).into_any_element()
    }

    fn task_row(&self, row: &TaskRow, cx: &App) -> Option<AnyElement> {
        let view = self.view.upgrade()?;
        match row {
            TaskRow::OnlyReads(why) => Some(named_line("only-reads", why.clone(), cx)),
            TaskRow::Prompt(text) => Some(you(text.clone(), cx)),
            TaskRow::Loop => view.read(cx).loop_line(cx),
            TaskRow::EveryArmIsOff => view.read(cx).every_arm_is_off(cx),
            TaskRow::LoopRun => Some(view.read(cx).loop_run().clone().into_any_element()),
            TaskRow::Compares => Some(view.read(cx).compare_cards().clone().into_any_element()),
            TaskRow::Summary => Some(view.read(cx).summary().clone().into_any_element()),
            TaskRow::AfterMerge => Some(view.read(cx).after_merge().clone().into_any_element()),
            TaskRow::Plan => Some(view.read(cx).plan_card().clone().into_any_element()),
        }
    }
}
