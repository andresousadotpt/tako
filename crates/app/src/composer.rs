use gpui::{
    App, BoxShadow, Context, Div, ElementId, Hsla, InteractiveElement, MouseButton, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, point, px,
};
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_component::input::{Textarea, TextareaState};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, Size};

use crate::labels;
use crate::parts::button::NamedButton;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const KEY_CONTEXT: &str = "Composer";
const SHADOW_ALPHA: f32 = 0.05;

pub fn text_state(window: &mut Window, cx: &mut Context<TextareaState>) -> TextareaState {
    TextareaState::new(window, cx)
        .auto_grow(1, 8)
        .submit_on_enter(true)
        .placeholder(labels::NEW_ARM_PLACEHOLDER)
}

pub fn card(border: Hsla, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(14.))
        .border_1()
        .border_color(border)
        .bg(hsla(cx.palette().raised))
        .shadow(shadow(cx))
}

pub fn body() -> Stateful<Div> {
    div()
        .id("composer")
        .debug_selector(|| "composer".to_string())
        .key_context(KEY_CONTEXT)
        .flex()
        .flex_col()
        .gap(px(14.))
        .pt(px(14.))
        .px(px(14.))
        .pb(px(10.))
}

pub fn text_field(input: Textarea, cx: &App) -> Div {
    div()
        .debug_selector(|| "composer-input".to_string())
        .mx(-Size::Medium.input_px())
        .my(-Size::Medium.input_py())
        .text_role(TextRole::Message, cx)
        .child(input)
}

pub fn note(text: String, cx: &App) -> Div {
    div()
        .debug_selector(|| "composer-note".to_string())
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

pub fn chip(id: impl Into<ElementId>, selector: &'static str, cx: &App) -> Button {
    let palette = cx.palette();
    Button::new(id)
        .debug_selector(move || selector.to_string())
        .custom(
            ButtonCustomVariant::new(cx)
                .color(hsla(palette.fill))
                .foreground(hsla(palette.label))
                .hover(hsla(palette.nav_highlight))
                .active(hsla(palette.nav_highlight)),
        )
        .xsmall()
        .bg(hsla(palette.fill))
        .h(px(23.))
        .px_2()
        .rounded(px(6.))
        .text_role(TextRole::Detail, cx)
}

pub fn send_button(
    enabled: bool,
    on_send: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let (fill, arrow) = if enabled {
        (palette.primary, palette.primary_text)
    } else {
        (palette.border, palette.faint)
    };
    let button = div()
        .id("send-button")
        .button_named(labels::SEND)
        .debug_selector(|| "send-button".to_string())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded_full()
        .bg(hsla(fill))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .tooltip(|window, cx| Tooltip::new(labels::SEND).build(window, cx))
        .child(
            Icon::new(IconName::ArrowUp)
                .size(px(16.))
                .text_color(hsla(arrow)),
        );
    if enabled {
        button
            .cursor_pointer()
            .on_click(move |_, window, cx| on_send(window, cx))
    } else {
        button
    }
}

pub fn error(selector: &'static str, message: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .debug_selector(move || selector.to_string())
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().error))
        .child(message.into())
}

fn shadow(cx: &App) -> Vec<BoxShadow> {
    let alpha = if cx.theme().is_dark() {
        cx.palette().shadow_alpha
    } else {
        SHADOW_ALPHA
    };
    vec![BoxShadow {
        color: Hsla::black().opacity(alpha),
        offset: point(px(0.), px(2.)),
        blur_radius: px(6.),
        spread_radius: px(0.),
        inset: false,
    }]
}
