use gpui::{
    AnyElement, App, BoxShadow, Context, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, point, px,
};

use super::DeleteSession;
use super::question::KeptLine;
use crate::labels;
use crate::parts::button::NamedButton;
use crate::sidebar;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 760.;
const FROM_BOTTOM: f32 = 24.;
const SHADOW_OPACITY: f32 = 0.08;
const CLOSE: &str = "✕";

pub fn render(lines: &[KeptLine], cx: &Context<DeleteSession>) -> AnyElement {
    div()
        .absolute()
        .left(px(sidebar::WIDTH))
        .right_0()
        .bottom(px(FROM_BOTTOM))
        .px_4()
        .flex()
        .justify_center()
        .child(notice(lines, cx))
        .into_any_element()
}

fn notice(lines: &[KeptLine], cx: &Context<DeleteSession>) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .id("kept-branch-notice")
        .debug_selector(|| "kept-branch-notice".to_string())
        .occlude()
        .flex()
        .items_start()
        .gap(px(5.))
        .w(px(WIDTH))
        .max_w_full()
        .px(px(14.))
        .py(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .shadow(vec![BoxShadow {
            color: Hsla::black().opacity(SHADOW_OPACITY),
            offset: point(px(0.), px(4.)),
            blur_radius: px(12.),
            spread_radius: px(0.),
            inset: false,
        }])
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text_soft))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .children(lines.iter().map(|line| kept_line(line, cx))),
        )
        .child(
            div()
                .id("kept-branch-close")
                .button_named(labels::CLOSE)
                .debug_selector(|| "kept-branch-close".to_string())
                .flex_none()
                .cursor_pointer()
                .text_color(hsla(palette.faint))
                .on_click(cx.listener(|delete, _, _, cx| delete.close_notice(cx)))
                .child(CLOSE),
        )
}

fn kept_line(line: &KeptLine, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(5.))
        .child(line.before.clone())
        .child(
            div()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(cx.palette().text))
                .child(line.branch.clone()),
        )
        .child(line.after.clone())
}
