use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use crate::editor::labels;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 36.;
const DOT: f32 = 6.;

pub struct Head {
    pub badge: Option<String>,
    pub path: SharedString,
    pub is_unsaved: bool,
    pub is_read_only: bool,
    pub arm: Option<String>,
    pub kind: SharedString,
    pub is_expanded: Option<bool>,
}

pub fn head(head: Head, on_expand: impl Fn(&mut App) + 'static, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_4()
        .h(px(HEIGHT))
        .px(px(14.))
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
                .children(head.is_read_only.then(|| read_only(cx)))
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
                .gap(px(14.))
                .child(head.kind)
                .children(
                    head.is_expanded
                        .map(|is_expanded| expand_button(is_expanded, on_expand, cx)),
                ),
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

fn read_only(cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "read-only".to_string())
        .flex_none()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(hsla(cx.palette().fill))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().label))
        .child(labels::READ_ONLY)
        .into_any_element()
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
