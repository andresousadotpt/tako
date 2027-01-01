use gpui::{
    AnyElement, App, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::task::Task;

use super::clock::Clock;
use super::row::{Ground, row, says, small, trouble};
use super::steps::{step_now, step_of};
use super::strip::Strip;
use crate::labels::{learning_session as texts, loop_run};
use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn strip_of(task: &Task, clock: &Entity<Clock>, cx: &App) -> Option<Strip> {
    task.learning.as_ref()?;
    Some(Strip {
        now: step_now(task.run.as_ref()?),
        time: clock.read(cx).time(task, cx),
    })
}

pub fn time_is_up(task: &Task, clock: &Entity<Clock>, cx: &App) -> Option<AnyElement> {
    step_of(task)?;
    let own = clock.read(cx);
    if !own.is_up(task, cx) {
        return None;
    }
    let keeps_going = clock.clone();
    let keep_going = button("keep-going", texts::KEEP_GOING, ButtonKind::Secondary, cx)
        .debug_selector(|| "keep-going".to_string())
        .on_click(move |_, _, cx| keeps_going.update(cx, |clock, cx| clock.keeps_going(cx)));
    let text = div()
        .child(says(texts::FINISH_THIS_PART, cx))
        .children(trouble(own.trouble(), cx));
    let shown = row(Ground::Ice, text, vec![keep_going.into_any_element()], cx)
        .debug_selector(|| "time-is-up".to_string());
    Some(shown.into_any_element())
}

pub fn no_source(
    task: &Task,
    pick_another: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let topic = task.learning.as_ref();
    let topic = topic.map_or("", |own| own.topic.name.as_str());
    let text = div()
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(cx.palette().soon))
                .child(loop_run::no_source_for(topic)),
        )
        .child(small(loop_run::ONLY_WHAT_A_SOURCE_SHOWS, cx));
    let another = button("pick-another", texts::PICK_ANOTHER, ButtonKind::Primary, cx)
        .debug_selector(|| "pick-another".to_string())
        .on_click(move |_, window, cx| pick_another(window, cx));
    row(Ground::Plain, text, vec![another.into_any_element()], cx)
        .min_h(px(60.))
        .debug_selector(|| "no-source".to_string())
}
