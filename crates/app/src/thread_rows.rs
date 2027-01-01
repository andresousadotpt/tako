use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    Styled, WeakEntity, div, px,
};
use gpui_base::TextSelection;

use crate::keep_rule::Line;
use crate::session_view::SessionView;
use crate::session_view::saved_answers::saved_answer;
use crate::task_rows::{TaskRow, TaskRows};
use crate::transcript_view::{ROW_GAP, Rows, named_line, you};

const GAP_ABOVE_THE_CARD: Pixels = px(16.);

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
            let shown = div().pt(gap).children(self.task_row(row, cx));
            return match row {
                TaskRow::Prompt(_) => self.with_what_you_keep(Line::TaskPrompt, shown, cx),
                _ => shown.into_any_element(),
            };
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
        let Some(arm) = &self.arm else {
            return div().into_any_element();
        };
        let row = div()
            .when(index == 0, |row| row.pt(gap))
            .child(arm.render(index, cx));
        self.with_what_you_keep(Line::Entry(arm.arm.clone(), index), row, cx)
    }

    fn with_what_you_keep(&self, line: Line, row: Div, cx: &App) -> AnyElement {
        let card = self
            .view
            .upgrade()
            .and_then(|view| view.read(cx).keep_rule_under(&line, cx));
        let saved = self
            .view
            .upgrade()
            .and_then(|view| view.read(cx).saved_answer_under(&line));
        let saved = saved.map(|note| saved_answer(note, self.view.clone(), cx));
        let view = self.view.clone();
        row.on_mouse_down(MouseButton::Right, move |event, window, cx| {
            let text = TextSelection::selected_text(window, cx);
            view.update(cx, |view, cx| {
                view.right_clicked(text, line.clone(), event.position, window, cx)
            })
            .ok();
        })
        .children(saved.map(|saved| div().pt(GAP_ABOVE_THE_CARD).child(saved)))
        .children(card.map(|card| div().pt(GAP_ABOVE_THE_CARD).child(card)))
        .into_any_element()
    }

    fn task_row(&self, row: &TaskRow, cx: &App) -> Option<AnyElement> {
        let view = self.view.upgrade()?;
        match row {
            TaskRow::OnlyReads(why) => Some(named_line("only-reads", why.clone(), cx)),
            TaskRow::Prompt(text) => Some(you("your-prompt", text.clone(), cx)),
            TaskRow::Loop => view.read(cx).loop_line(cx),
            TaskRow::EveryArmIsOff => view.read(cx).every_arm_is_off(cx),
            TaskRow::LoopRun => Some(view.read(cx).loop_run().clone().into_any_element()),
            TaskRow::YourPart(blank) => view.read(cx).your_part(blank, cx),
            TaskRow::ExplainCard(_) => {
                Some(view.read(cx).explain_card().clone().into_any_element())
            }
            TaskRow::LearningCard(_) => view.read(cx).learning_card(cx),
            TaskRow::Compares => Some(view.read(cx).compare_cards().clone().into_any_element()),
            TaskRow::Retro => Some(view.read(cx).retro_card().clone().into_any_element()),
            TaskRow::SavedAsANote => Some(named_line(
                "saved-as-a-note",
                crate::labels::retro::SAVED.to_string(),
                cx,
            )),
            TaskRow::Explained => view.read(cx).how_the_explain_ended(cx),
            TaskRow::LearningTook(text) => Some(named_line("learning-took", text.clone(), cx)),
            TaskRow::DebtReminder => Some(view.read(cx).debt_reminder().clone().into_any_element()),
            TaskRow::NoPracticeItem => Some(named_line(
                "no-practice-item",
                crate::labels::practice::NO_ITEM.to_string(),
                cx,
            )),
            TaskRow::Summary => Some(view.read(cx).summary().clone().into_any_element()),
            TaskRow::AfterMerge => Some(view.read(cx).after_merge().clone().into_any_element()),
            TaskRow::Plan => Some(view.read(cx).plan_card().clone().into_any_element()),
        }
    }
}
