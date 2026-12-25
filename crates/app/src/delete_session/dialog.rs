use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Styled, div, px,
};

use super::DeleteSession;
use crate::focus::stays_inside;
use crate::parts::dialog::{dialog_box, over_the_window};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub struct Dialog {
    pub id: &'static str,
    pub width: f32,
    pub gap: f32,
    pub content: Vec<AnyElement>,
}

impl Dialog {
    pub fn render(self, focus: &FocusHandle, cx: &Context<DeleteSession>) -> AnyElement {
        over_the_window("delete-session-scrim", self.panel(focus, cx), cx)
    }

    fn panel(self, focus: &FocusHandle, cx: &Context<DeleteSession>) -> impl IntoElement {
        dialog_box(self.id, self.width, cx)
            .gap(px(self.gap))
            .track_focus(focus)
            .map(|panel| stays_inside(panel, focus))
            .on_key_down(cx.listener(|delete, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    delete.dismiss(window, cx);
                }
            }))
            .children(self.content)
    }
}

pub fn detail(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .line_height(px(18.))
        .text_color(hsla(cx.palette().muted))
        .child(text)
}
