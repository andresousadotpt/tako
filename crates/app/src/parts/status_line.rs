use gpui::prelude::FluentBuilder;
use gpui::{
    App, ClickEvent, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::parts::button::{NamedButton, text_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 24.;
const GAP: f32 = 14.;
const GAP_BEFORE_A_COMMAND: f32 = 9.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Plain,
    Working,
    Good,
    Warning,
    Bad,
}

pub type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub struct StatusNote {
    pub text: SharedString,
    pub tone: StatusTone,
    pub command: Option<SharedString>,
    pub button: Option<Stateful<Div>>,
    pub on_click: Option<OnClick>,
}

impl StatusNote {
    pub fn plain(text: impl Into<SharedString>) -> StatusNote {
        StatusNote {
            text: text.into(),
            tone: StatusTone::Plain,
            command: None,
            button: None,
            on_click: None,
        }
    }
}

pub fn status_line(
    place: SharedString,
    note: Option<StatusNote>,
    at_the_right: Option<SharedString>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(GAP))
        .h(px(HEIGHT))
        .px(px(14.))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(palette.muted))
        .child(div().flex_none().child(place))
        .children(note.map(|note| status_note(note, cx)))
        .children(at_the_right.map(|text| {
            div()
                .debug_selector(|| "status-right".to_string())
                .min_w_0()
                .ml_auto()
                .truncate()
                .child(text)
        }))
}

fn status_note(note: StatusNote, cx: &App) -> Div {
    let palette = cx.palette();
    let color = match note.tone {
        StatusTone::Plain => palette.label,
        StatusTone::Working => palette.tako_blue_text,
        StatusTone::Good => palette.success,
        StatusTone::Warning => palette.soon,
        StatusTone::Bad => palette.error,
    };
    div()
        .flex()
        .items_center()
        .min_w_0()
        .child(
            div()
                .id("status-note")
                .debug_selector(|| "status-note".to_string())
                .min_w_0()
                .truncate()
                .text_color(hsla(color))
                .when_some(note.on_click, |text, on_click| {
                    text.button_named(note.text.clone())
                        .cursor_pointer()
                        .on_click(on_click)
                })
                .child(note.text),
        )
        .children(note.command.map(|command| {
            div()
                .min_w_0()
                .ml(px(GAP_BEFORE_A_COMMAND))
                .truncate()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.text_soft))
                .child(command)
        }))
        .children(note.button.map(|button| button.ml(px(GAP))))
}

pub fn status_button(
    id: &'static str,
    label: impl Into<SharedString>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let label = label.into();
    text_button(div().id(id), label.clone(), cx)
        .debug_selector(move || id.to_string())
        .flex_none()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(label)
        .on_click(on_click)
}
