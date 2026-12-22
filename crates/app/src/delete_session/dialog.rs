use gpui::{
    AnyElement, App, BoxShadow, Context, Div, FocusHandle, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Styled, deferred, div, point, px, relative,
};

use super::DeleteSession;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LOWEST_TOP: f32 = 245. / 900.;
const PRIORITY: usize = 300;
const SHADOW_OPACITY: f32 = 0.25;

pub struct Dialog {
    pub id: &'static str,
    pub width: f32,
    pub gap: f32,
    pub content: Vec<AnyElement>,
}

impl Dialog {
    pub fn render(self, focus: &FocusHandle, cx: &Context<DeleteSession>) -> AnyElement {
        let palette = cx.palette();
        let scrim = div()
            .id("delete-session-scrim")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .occlude()
            .bg(hsla(palette.dim).opacity(palette.dim_alpha))
            .child(div().flex_1().max_h(relative(LOWEST_TOP)))
            .child(self.panel(focus, cx))
            .child(div().flex_1());
        deferred(scrim).with_priority(PRIORITY).into_any_element()
    }

    fn panel(self, focus: &FocusHandle, cx: &Context<DeleteSession>) -> impl IntoElement {
        let palette = cx.palette();
        let id = self.id;
        div()
            .flex_none()
            .id(id)
            .debug_selector(move || id.to_string())
            .track_focus(focus)
            .on_key_down(cx.listener(|delete, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    delete.dismiss(window, cx);
                }
            }))
            .flex()
            .flex_col()
            .gap(px(self.gap))
            .w(px(self.width))
            .px_5()
            .pt_5()
            .pb_4()
            .rounded(px(14.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .shadow(vec![BoxShadow {
                color: Hsla::black().opacity(palette.shadow_alpha.max(SHADOW_OPACITY)),
                offset: point(px(0.), px(24.)),
                blur_radius: px(60.),
                spread_radius: px(0.),
                inset: false,
            }])
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.text_soft))
            .children(self.content)
    }
}

pub fn title_line(cx: &App) -> Div {
    div()
        .text_size(px(15.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hsla(cx.palette().text))
}

pub fn detail(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .line_height(px(18.))
        .text_color(hsla(cx.palette().muted))
        .child(text)
}
