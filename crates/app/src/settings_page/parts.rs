use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::settings_page::labels;
use crate::settings_page::rows::Row;
use crate::settings_page::sections::Section;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Problem(String),
    Failure(String),
}

pub struct RowLook<'a> {
    pub row: &'a Row,
    pub detail: &'a str,
    pub note: Option<Note>,
    pub is_off: bool,
}

pub fn card(rows: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
    let border = hsla(cx.palette().border);
    let rows = rows.into_iter().enumerate().map(move |(index, row)| {
        div()
            .when(index > 0, |line| line.border_t_1().border_color(border))
            .child(row)
    });
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(border)
        .bg(hsla(cx.palette().background))
        .children(rows)
}

pub fn row(look: RowLook, control: impl IntoElement, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let (id, name) = (look.row.id, look.row.name);
    let (title, detail) = if look.is_off {
        (palette.faint, palette.faint)
    } else {
        (palette.text, palette.muted)
    };
    let text = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(3.))
        .child(
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(title))
                .child(name),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(detail))
                .child(look.detail.to_string()),
        )
        .children(look.note.map(|note| note_line(id, note, cx)));
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px(px(14.))
        .py(px(12.))
        .child(text)
        .child(control)
        .into_any_element()
}

fn note_line(row: &'static str, note: Note, cx: &App) -> Div {
    let palette = cx.palette();
    let (color, kind, text) = match note {
        Note::Problem(text) => (palette.soon, "problem", text),
        Note::Failure(text) => (palette.error, "failure", text),
    };
    div()
        .debug_selector(move || format!("{row}-{kind}"))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(text)
}

pub fn block_heading(text: &'static str, cx: &App) -> Div {
    div()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

pub fn quiet_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_none()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text.into())
}

pub fn section_row(section: Section, is_picked: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let highlight = hsla(palette.nav_highlight);
    let (role, color) = match (section.is_built(), is_picked) {
        (false, _) => (TextRole::Body, palette.faint),
        (true, true) => (TextRole::Label, palette.text),
        (true, false) => (TextRole::Body, palette.text_soft),
    };
    div()
        .id(section.id())
        .debug_selector(move || section.id().to_string())
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(30.))
        .px(px(10.))
        .rounded(px(6.))
        .text_role(role, cx)
        .text_color(hsla(color))
        .when(is_picked, |row| row.bg(highlight))
        .when(section.is_built(), |row| {
            row.cursor_pointer()
                .hover(move |style| style.bg(highlight))
                .active(move |style| style.bg(highlight))
        })
        .child(section.label())
        .children((!section.is_built()).then(|| soon_badge(cx)))
}

fn soon_badge(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex_none()
        .px(px(7.))
        .py(px(2.))
        .rounded_full()
        .bg(hsla(palette.soon_badge))
        .text_role(TextRole::Section, cx)
        .text_color(hsla(palette.soon))
        .child(labels::SOON)
}
