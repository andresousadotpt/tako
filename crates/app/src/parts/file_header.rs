use gpui::{
    App, Div, InteractiveElement, ParentElement, SharedString, Stateful, Styled, Window, div, px,
};
use tako_terminal::visible;

use crate::labels;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::story_list::LineCounts;
use crate::text_width::text_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const HEIGHT: f32 = 36.;
pub const ROW_HEIGHT: f32 = 32.;
const ROW: &str = "file-row";
const BADGE: f32 = 16.;
pub const GAP: f32 = 8.;
const SIDES: f32 = 32.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileNote {
    Counts(LineCounts),
    WorkingOnIt(String),
}

pub fn file_header(
    repo: &str,
    path: SharedString,
    pins: Vec<Stateful<Div>>,
    note: Option<FileNote>,
    cx: &App,
) -> Div {
    header(repo, cx)
        .child(path_before(&pins, path, cx))
        .children(pins)
        .children(note.map(|note| file_note(note, cx)))
}

pub fn path_before(pins: &[Stateful<Div>], path: SharedString, cx: &App) -> Div {
    let text = path_text(path, cx);
    if pins.is_empty() {
        text
    } else {
        text.text_ellipsis_start()
    }
}

pub fn width_with_no_pins(path: &str, note: Option<&FileNote>, window: &Window, cx: &App) -> f32 {
    let mono = |text: String| text_width(&text, TextRole::Mono, window, cx);
    let note = note.map(|note| match note {
        FileNote::Counts(counts) => {
            let added = mono(labels::added_lines(counts.added));
            added + GAP + mono(labels::removed_lines(counts.removed))
        }
        FileNote::WorkingOnIt(who) => text_width(who, TextRole::Detail, window, cx),
    });
    let path = mono(visible(path));
    SIDES + BADGE + GAP + path + note.map_or(0., |note| GAP + note)
}

pub fn repo_note(repo: &str, text: SharedString, cx: &App) -> Div {
    header(repo, cx).child(
        div()
            .min_w_0()
            .truncate()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().text_soft))
            .child(text),
    )
}

pub fn file_row(repo: &str, path: SharedString, note: Option<FileNote>, cx: &App) -> Div {
    let palette = cx.palette();
    let (fill, text) = (hsla(palette.fill), hsla(palette.text));
    div()
        .group(ROW)
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(ROW_HEIGHT))
        .px_2()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |row| row.bg(fill))
        .children(badge_unless_scratch(repo, BadgeSize::Medium, cx))
        .child(path_text(path, cx).group_hover(ROW, move |path| path.text_color(text)))
        .children(note.map(|note| file_note(note, cx)))
}

pub fn header(repo: &str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(HEIGHT))
        .px_4()
        .bg(hsla(cx.palette().subtle))
        .border_b_1()
        .border_color(hsla(cx.palette().border))
        .children(badge_unless_scratch(repo, BadgeSize::Medium, cx))
}

pub fn path_text(path: SharedString, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w(px(80.))
        .truncate()
        .text_role(TextRole::Mono, cx)
        .text_color(hsla(cx.palette().text_soft))
        .child(visible(&path))
}

pub fn file_note(note: FileNote, cx: &App) -> Div {
    let palette = cx.palette();
    match note {
        FileNote::Counts(counts) => div()
            .flex()
            .flex_none()
            .gap_2()
            .text_role(TextRole::Mono, cx)
            .child(
                div()
                    .text_color(hsla(palette.success))
                    .child(labels::added_lines(counts.added)),
            )
            .child(
                div()
                    .text_color(hsla(palette.error))
                    .child(labels::removed_lines(counts.removed)),
            ),
        FileNote::WorkingOnIt(who) => div()
            .flex_none()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.tako_blue_text))
            .child(who),
    }
}
