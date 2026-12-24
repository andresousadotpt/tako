use gpui::{App, Div, ParentElement, SharedString, Stateful, Styled, div, px};
use tako_terminal::visible;

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEAD: f32 = 40.;
const FOOT: f32 = 24.;
const CANCEL_KEYS: &str = "esc cancel";
const APPLY_KEYS: &str = "⌘↵ apply";

pub enum Title {
    Rename {
        old: SharedString,
        new: SharedString,
    },
    Fix(SharedString),
}

pub fn edit_preview_head(
    title: &Title,
    counts: Option<SharedString>,
    buttons: Vec<Stateful<Div>>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let counts = counts.map(|counts| {
        div()
            .flex_none()
            .pl(px(3.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(counts)
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_4()
        .h(px(HEAD))
        .pl_4()
        .pr_3()
        .border_b_1()
        .border_color(hsla(palette.border))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(7.))
                .children(words_of(title, cx))
                .children(counts),
        )
        .child(div().flex().flex_none().gap_2().children(buttons))
}

fn words_of(title: &Title, cx: &App) -> Vec<Div> {
    let text = hsla(cx.palette().text);
    let bold = |words: String| {
        let role = TextRole::Label;
        div().text_role(role, cx).text_color(text).child(words)
    };
    let name = |name: &str| {
        div()
            .min_w_0()
            .truncate()
            .text_role(TextRole::Mono, cx)
            .text_color(text)
            .child(visible(name))
    };
    match title {
        Title::Rename { old, new } => vec![
            bold("Rename".to_string()).flex_none(),
            name(old),
            bold("to".to_string()).flex_none(),
            name(new),
        ],
        Title::Fix(title) => vec![bold(visible(title)).min_w_0().truncate()],
    }
}

pub fn edit_preview_foot(says: &'static str, can_apply: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let keys = div()
        .flex()
        .flex_none()
        .gap(px(14.))
        .child(CANCEL_KEYS)
        .children(can_apply.then_some(APPLY_KEYS));
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_4()
        .h(px(FOOT))
        .px(px(14.))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(palette.muted))
        .child(div().min_w_0().truncate().child(says))
        .child(keys)
}
