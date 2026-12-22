use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_component::tooltip::Tooltip;
use gpui_kit_assets::IconName;

use crate::actions::CloseWindow;
use crate::editor::labels;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 36.;
const DOT: f32 = 6.;
const CLOSE_BUTTON: f32 = 20.;
const CLOSE_ICON: f32 = 14.;
const GAP: f32 = 14.;
const GAP_BEFORE_CLOSE: f32 = 7.;
const SPACE_AFTER_CLOSE: f32 = 10.;

pub struct Head {
    pub badge: Option<String>,
    pub path: SharedString,
    pub is_unsaved: bool,
    pub pill: Option<Pill>,
    pub arm: Option<String>,
    pub kind: SharedString,
    pub is_expanded: Option<bool>,
    pub buttons: Vec<Stateful<Div>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pill {
    ReadOnly,
    Compare,
}

pub fn head(head: Head, on_expand: impl Fn(&mut App) + 'static, cx: &App) -> Div {
    let palette = cx.palette();
    let can_close = head.buttons.is_empty();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_4()
        .h(px(HEIGHT))
        .pl(px(14.))
        .pr(px(if can_close { SPACE_AFTER_CLOSE } else { GAP }))
        .border_b_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted))
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .gap_2()
                .children(
                    head.badge
                        .map(|badge| repo_badge(&badge, BadgeSize::Medium, cx)),
                )
                .child(
                    div()
                        .debug_selector(|| "editor-path".to_string())
                        .min_w_0()
                        .truncate()
                        .text_ellipsis_start()
                        .text_role(TextRole::Body, cx)
                        .text_color(hsla(palette.text))
                        .child(head.path),
                )
                .children(head.is_unsaved.then(|| unsaved_dot(cx)))
                .children(head.pill.map(|pill| pill.render(cx)))
                .children(head.arm.map(|arm| {
                    div()
                        .debug_selector(|| "editor-arm".to_string())
                        .flex_none()
                        .child(arm)
                })),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(if can_close { GAP } else { 6. }))
                .child(head.kind)
                .children(
                    head.is_expanded
                        .map(|is_expanded| expand_button(is_expanded, on_expand, cx)),
                )
                .children(can_close.then(|| close_button(cx)))
                .children(head.buttons),
        )
}

fn unsaved_dot(cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "unsaved".to_string())
        .flex_none()
        .size(px(DOT))
        .rounded_full()
        .bg(hsla(cx.palette().tako_blue_text))
        .into_any_element()
}

impl Pill {
    fn render(self, cx: &App) -> AnyElement {
        let (selector, label) = match self {
            Pill::ReadOnly => ("read-only", labels::READ_ONLY),
            Pill::Compare => ("comparing", labels::COMPARE),
        };
        div()
            .debug_selector(|| selector.to_string())
            .flex_none()
            .px(px(6.))
            .py(px(2.))
            .rounded(px(4.))
            .bg(hsla(cx.palette().fill))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(cx.palette().label))
            .child(label)
            .into_any_element()
    }
}

fn expand_button(
    is_expanded: bool,
    on_expand: impl Fn(&mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let hover = hsla(cx.palette().text);
    let (icon, label) = if is_expanded {
        (IconName::Minimize2, labels::COLLAPSE)
    } else {
        (IconName::Maximize2, labels::EXPAND)
    };
    div()
        .id(ElementId::from("expand-editor"))
        .debug_selector(|| "expand-editor".to_string())
        .flex()
        .items_center()
        .gap(px(5.))
        .cursor_pointer()
        .hover(move |style| style.text_color(hover))
        .on_click(move |_, _, cx| on_expand(cx))
        .child(Icon::new(icon).size(px(10.)))
        .child(label)
}

fn close_button(cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let (fill, hover) = (hsla(palette.nav_highlight), hsla(palette.text));
    div()
        .id("close-editor")
        .debug_selector(|| "close-editor".to_string())
        .flex()
        .items_center()
        .justify_center()
        .ml(px(GAP_BEFORE_CLOSE - GAP))
        .size(px(CLOSE_BUTTON))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(move |style| style.bg(fill).text_color(hover))
        .tooltip(|window, cx| {
            Tooltip::new(labels::CLOSE)
                .action(&CloseWindow, None)
                .gap(px(4.))
                .build(window, cx)
        })
        .on_click(|_, window, cx| window.dispatch_action(Box::new(CloseWindow), cx))
        .child(Icon::new(IconName::X).size(px(CLOSE_ICON)))
}
