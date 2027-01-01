use gpui::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::explain::ExplainState;
use tako_protocol::learning_session::LearningSession;
use tako_protocol::task::{LoopRunState, Task};
use tako_terminal::visible;

use super::row::{Ground, row, small, title, trouble};
use super::step_card::{GoesOn, StepCard, go_on_button};
use super::steps::{Step, step_of};
use crate::labels::{explain as labels, learning_session as texts};
use crate::theme::{TakoTheme, hsla};

pub fn how_it_ended(task: &Task, card: &Entity<StepCard>, cx: &App) -> Option<AnyElement> {
    let own = task.learning.as_ref()?;
    let ExplainState::Right { why, .. } = &task.explain.as_ref()?.state else {
        return None;
    };
    let waits = waits_for_you_to_read_it(task, own);
    let text = div()
        .flex()
        .items_start()
        .gap(px(7.))
        .child(
            div().mt(px(3.)).flex_none().child(
                Icon::new(IconName::Check)
                    .size(px(13.))
                    .text_color(hsla(cx.palette().success)),
            ),
        )
        .child(
            div()
                .min_w_0()
                .child(title(labels::right(&visible(why)), cx))
                .children(texts::off_your_ledger(&own.cleared).map(|text| small(text, cx)))
                .children(trouble(card.read(cx).trouble().filter(|_| waits), cx)),
        );
    let is_sending = card.read(cx).is_sending();
    let go_on = waits.then(|| go_on_button(card, is_sending, GoesOn::AfterTheRightAnswer, cx));
    let shown = row(Ground::Plain, text, go_on.into_iter().collect(), cx)
        .min_h(px(58.))
        .debug_selector(|| "explain-ended".to_string());
    Some(shown.into_any_element())
}

fn waits_for_you_to_read_it(task: &Task, own: &LearningSession) -> bool {
    let run = task.run.as_ref();
    let waits = run.is_some_and(|run| run.state == LoopRunState::WaitsForYourPart);
    let has_no_items = own.due.as_ref().is_none_or(Vec::is_empty);
    waits && has_no_items && step_of(task) == Some(Step::Review)
}
