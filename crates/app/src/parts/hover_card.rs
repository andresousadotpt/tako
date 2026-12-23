use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px, rems,
};
use gpui_component::text::{TextView, TextViewStyle};

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 330.;
const TALLEST_TEXT: f32 = 240.;

pub fn hover_card(
    about: TextView,
    defined_in: Option<SharedString>,
    action: Option<AnyElement>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    raised(8., cx)
        .flex_col()
        .gap(px(6.))
        .w(px(WIDTH))
        .px(px(12.))
        .py(px(11.))
        .child(text(about, cx))
        .children(defined_in.map(|path| {
            div()
                .debug_selector(|| "hover-file".to_string())
                .truncate()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(path)
        }))
        .children(action)
}

fn text(about: TextView, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    let role = TextRole::MonoSmall;
    let code = gpui::StyleRefinement::default()
        .bg(gpui::transparent_black())
        .p_0()
        .border_0()
        .rounded_none()
        .font_family(role.font(cx).family)
        .text_size(px(role.style().size));
    let style = TextViewStyle::default()
        .paragraph_gap(rems(0.375))
        .code_block(code);
    div()
        .id("hover-text")
        .max_h(px(TALLEST_TEXT))
        .overflow_y_scroll()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .child(about.style(style).code_block_actions(|_, _, _| gpui::Empty))
}

pub fn action(keys: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    div()
        .id(label)
        .flex()
        .gap(px(6.))
        .cursor_pointer()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(keys)
        .child(label)
}
