use gpui::{App, Div, InteractiveElement, ParentElement, Styled, Window, div, px};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use super::clock::TimeShown;
use super::steps::Step;
use crate::labels::learning_session as texts;
use crate::text_width::text_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 38.;
const PADDING: f32 = 12.;
const MARK: f32 = 11.;
const AFTER_A_MARK: f32 = 6.;
const BETWEEN_STEPS: f32 = 20.;
const BEFORE_THE_TIME: f32 = 16.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strip {
    pub now: Option<Step>,
    pub time: Option<TimeShown>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Done,
    Now,
    Next,
}

impl Mark {
    fn of(place: usize, now: Option<Step>) -> Mark {
        match now.map(Step::place) {
            Some(now) if place == now => Mark::Now,
            Some(now) if place > now => Mark::Next,
            _ => Mark::Done,
        }
    }

    fn role(self) -> TextRole {
        match self {
            Mark::Now => TextRole::Label,
            Mark::Done | Mark::Next => TextRole::Body,
        }
    }
}

impl Strip {
    pub fn render(&self, room: Option<f32>, window: &Window, cx: &App) -> Div {
        let palette = cx.palette();
        self.row(room, window, cx)
            .h(px(HEIGHT))
            .px(px(PADDING))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
    }

    pub fn row(&self, room: Option<f32>, window: &Window, cx: &App) -> Div {
        let palette = cx.palette();
        let fits = room.is_none_or(|room| self.width(window, cx) + 2. * (PADDING + 1.) <= room);
        let steps = match self.now {
            Some(now) if !fits => only_now(now, cx),
            _ => self.every_step(cx),
        };
        let time = self.time.as_ref().map(|time| {
            let (role, color) = if time.is_short {
                (TextRole::Label, palette.soon)
            } else {
                (TextRole::Body, palette.muted)
            };
            div()
                .debug_selector(|| "learning-time".to_string())
                .flex_none()
                .text_role(role, cx)
                .text_color(hsla(color))
                .child(time.text.clone())
        });
        div()
            .debug_selector(|| "learning-strip".to_string())
            .flex()
            .items_center()
            .justify_between()
            .child(steps)
            .children(time)
    }

    fn every_step(&self, cx: &App) -> Div {
        let steps = texts::STEPS.iter().enumerate();
        let steps = steps.map(|(place, name)| one_step(name, Mark::of(place, self.now), cx));
        div().flex().gap(px(BETWEEN_STEPS)).children(steps)
    }

    fn width(&self, window: &Window, cx: &App) -> f32 {
        let steps = texts::STEPS.iter().enumerate().map(|(place, name)| {
            let role = Mark::of(place, self.now).role();
            MARK + AFTER_A_MARK + text_width(name, role, window, cx)
        });
        let gaps = BETWEEN_STEPS * (texts::STEPS.len() - 1) as f32;
        let time = self.time.as_ref().map_or(0., |time| {
            BEFORE_THE_TIME + text_width(&time.text, TextRole::Label, window, cx)
        });
        steps.sum::<f32>() + gaps + time
    }
}

fn only_now(now: Step, cx: &App) -> Div {
    let place = now.place();
    let done = (place > 0).then(|| drawn(Mark::Done, cx));
    div()
        .debug_selector(|| "only-the-step-now".to_string())
        .flex()
        .items_center()
        .gap(px(AFTER_A_MARK))
        .children(done)
        .child(one_step(texts::STEPS[place], Mark::Now, cx))
        .child(
            div()
                .ml(px(4.))
                .text_role(TextRole::Body, cx)
                .text_color(hsla(cx.palette().muted))
                .child(texts::step_of_all(place)),
        )
}

fn one_step(name: &'static str, mark: Mark, cx: &App) -> Div {
    div()
        .debug_selector(move || format!("step-{name}-{mark:?}"))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(AFTER_A_MARK))
        .child(drawn(mark, cx))
        .child(named(name, mark, cx))
}

fn named(name: &'static str, mark: Mark, cx: &App) -> Div {
    let palette = cx.palette();
    let color = match mark {
        Mark::Now => palette.text,
        Mark::Done | Mark::Next => palette.muted,
    };
    div()
        .text_role(mark.role(), cx)
        .text_color(hsla(color))
        .child(name)
}

fn drawn(mark: Mark, cx: &App) -> Div {
    let palette = cx.palette();
    let place = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(MARK));
    match mark {
        Mark::Done => place.child(
            Icon::new(IconName::Check)
                .size(px(MARK + 2.))
                .text_color(hsla(palette.success)),
        ),
        Mark::Now => place.child(
            div()
                .size(px(9.))
                .rounded_full()
                .bg(hsla(palette.tako_blue)),
        ),
        Mark::Next => place.child(
            div()
                .size(px(9.))
                .rounded_full()
                .border(px(1.5))
                .border_color(hsla(palette.muted)),
        ),
    }
}
