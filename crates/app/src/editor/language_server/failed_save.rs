use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::editor::view::EditorView;
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::theme::{TakoTheme, hsla};

const LINE_GAP: f32 = 4.;

pub fn failed_save_text(why: String, what_still_works: String, cx: &Context<EditorView>) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "failed-save".to_string())
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(LINE_GAP))
        .text_color(hsla(palette.muted))
        .child(div().text_color(hsla(palette.error)).child(why))
        .child(what_still_works)
}

pub fn ask_about_failed_save(cx: &Context<EditorView>) -> Stateful<Div> {
    let id = "ask-about-failed-save";
    button(id, ASK_AN_AGENT, ButtonKind::Secondary, cx)
        .debug_selector(|| id.to_string())
        .on_click(cx.listener(|view, _, _, cx| view.ask_an_agent_about_the_failed_save(cx)))
}

pub fn cant_ask(error: SharedString, cx: &Context<EditorView>) -> Div {
    div()
        .debug_selector(|| "cant-ask-about-failed-save".to_string())
        .pt(px(LINE_GAP))
        .text_color(hsla(cx.palette().error))
        .child(error)
}
