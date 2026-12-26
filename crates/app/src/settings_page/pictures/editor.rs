use gpui::{App, Div, ParentElement, Styled, div, px};
use gpui_component::ActiveTheme;

use crate::parts::key_cap::key_to_press;
use crate::settings_page::pictures::code::{LINE, PLAIN, Piece, code_line};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla, syntax};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Example {
    ListAsYouType,
    ListWithAKey,
    NoList,
    NoInlayHints,
    InlayHints,
    NoSemanticColors,
    SemanticColors,
    NoGhost,
    Ghost,
}

const LINE_GAP: f32 = 4.;
const YOUR_LINE: [Piece; 6] = [
    ("keyword", "await"),
    (PLAIN, " "),
    ("function", "sleep"),
    (PLAIN, "("),
    ("number", "200"),
    (PLAIN, ")"),
];

pub fn draw(example: Example, cx: &App) -> Div {
    let palette = cx.palette();
    let card = div()
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text))
        .px(px(11.));
    match example {
        Example::ListAsYouType => card.pt(px(10.)).child(typed_text(cx)).child(names(cx)),
        Example::ListWithAKey => card.pt(px(10.)).child(typed_text(cx)).child(key(cx)),
        Example::NoList => card.pt(px(10.)).child(typed_text(cx)),
        Example::NoInlayHints => two_lines(card, a_wait(None, cx), a_call(None, cx)),
        Example::InlayHints => two_lines(
            card,
            a_wait(Some(": number"), cx),
            a_call(Some("tries:"), cx),
        ),
        Example::NoSemanticColors => a_check(card, [PLAIN, PLAIN], cx),
        Example::SemanticColors => a_check(card, ["number", "type"], cx),
        Example::NoGhost => card.pt(px(15.)).child(your_line(cx)),
        Example::Ghost => card
            .pt(px(15.))
            .child(your_line(cx))
            .child(the_agents_line(cx)),
    }
}

fn code(pieces: &[Piece], cx: &App) -> Div {
    let theme = syntax::chosen(cx).theme(cx.theme().mode);
    code_line(pieces, theme, cx)
}

fn line() -> Div {
    div().flex().items_center().h(px(LINE))
}

fn two_lines(card: Div, first: Div, second: Div) -> Div {
    card.flex()
        .flex_col()
        .pt(px(13.))
        .gap(px(LINE_GAP))
        .child(first)
        .child(second.pl(px(12.)))
}

fn typed_text(cx: &App) -> Div {
    let caret = div()
        .w(px(1.5))
        .h(px(14.))
        .bg(hsla(cx.palette().tako_blue_text));
    line().child(code(&[(PLAIN, "api.re")], cx)).child(caret)
}

fn names(cx: &App) -> Div {
    let palette = cx.palette();
    let name = |name: &'static str| {
        code(&[(PLAIN, name)], cx)
            .flex()
            .items_center()
            .h(px(16.))
            .px(px(5.))
            .rounded(px(3.))
    };
    div()
        .absolute()
        .left(px(47.))
        .top(px(27.))
        .w(px(92.))
        .h(px(36.))
        .p(px(1.))
        .rounded(px(5.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.raised))
        .child(name("retry").bg(hsla(palette.fill)))
        .child(name("reset"))
}

fn key(cx: &App) -> Div {
    div()
        .absolute()
        .left(px(47.))
        .top(px(35.))
        .flex()
        .gap_1()
        .child(key_to_press("⌃", cx))
        .child(key_to_press("Space", cx))
}

fn hint(text: &'static str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex_none()
        .px(px(3.))
        .rounded(px(3.))
        .bg(hsla(palette.nav_highlight))
        .text_role(TextRole::MonoSmall, cx)
        .text_color(hsla(palette.muted))
        .child(text)
}

fn a_wait(type_hint: Option<&'static str>, cx: &App) -> Div {
    line()
        .child(code(&[("keyword", "const"), (PLAIN, " wait")], cx))
        .children(type_hint.map(|text| hint(text, cx)))
        .child(code(&[(PLAIN, " =")], cx))
}

fn a_call(name_hint: Option<&'static str>, cx: &App) -> Div {
    line()
        .child(code(&[("function", "sleep"), (PLAIN, "(")], cx))
        .children(name_hint.map(|text| hint(text, cx).mr(px(2.))))
        .child(code(&[("number", "3"), (PLAIN, ")")], cx))
}

fn a_check(card: Div, [constant, kind]: [&'static str; 2], cx: &App) -> Div {
    let check = [
        ("keyword", "if"),
        (PLAIN, " (tries > "),
        (constant, "MAX"),
        (PLAIN, ")"),
    ];
    let throw = [
        ("keyword", "throw new"),
        (PLAIN, " "),
        (kind, "TooLate"),
        (PLAIN, "()"),
    ];
    two_lines(
        card,
        line().child(code(&check, cx)),
        line().child(code(&throw, cx)),
    )
}

fn your_line(cx: &App) -> Div {
    line().child(code(&YOUR_LINE, cx))
}

fn the_agents_line(cx: &App) -> Div {
    let palette = cx.palette();
    let ghost = code(&[(PLAIN, "await sleep(wait(i))")], cx)
        .italic()
        .text_color(hsla(palette.muted));
    div().child(line().child(ghost)).child(
        div()
            .text_role(TextRole::Small, cx)
            .text_size(px(9.))
            .text_color(hsla(palette.faint))
            .child("Writer"),
    )
}
