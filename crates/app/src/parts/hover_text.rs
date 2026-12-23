use gpui::{AnyView, App, SharedString, Styled, Window, px};
use gpui_component::tooltip::Tooltip;

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn hover_text(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        Tooltip::new(text.clone())
            .text_role(TextRole::Small, cx)
            .text_color(hsla(cx.palette().text))
            .rounded(px(6.))
            .px(px(9.))
            .py(px(6.))
            .build(window, cx)
    }
}
