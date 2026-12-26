use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, Stateful, Styled, Window, anchored, div, point, px,
};

use crate::focus::stays_inside;
use crate::parts::dialog::{dialog_box, over_the_window, title_line};

pub const QUESTION_WIDTH: f32 = 460.;

pub struct QuestionDialog {
    pub id: &'static str,
    pub width: f32,
    pub title: SharedString,
    pub text: SharedString,
    pub rows: Option<AnyElement>,
    pub buttons: Vec<Stateful<Div>>,
}

pub fn question_dialog(
    question: QuestionDialog,
    focus: &FocusHandle,
    on_escape: impl Fn(&mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let scrim = question.id;
    let card = card(question, focus, on_escape, cx);
    from_anywhere(scrim, card, window, cx)
}

pub fn from_anywhere(
    scrim: &'static str,
    dialog: impl IntoElement,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let area = window.viewport_size();
    let whole_window = div()
        .w(area.width)
        .h(area.height)
        .child(over_the_window(scrim, dialog, cx));
    anchored()
        .position(point(px(0.), px(0.)))
        .child(whole_window)
        .into_any_element()
}

fn card(
    question: QuestionDialog,
    focus: &FocusHandle,
    on_escape: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    dialog_box(question.id, question.width, cx)
        .track_focus(focus)
        .map(|card| stays_inside(card, focus))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                on_escape(window, cx);
            }
        })
        .child(title_line(cx).child(question.title))
        .child(div().child(question.text))
        .children(question.rows)
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .children(question.buttons),
        )
}
