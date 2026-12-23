use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Styled, div, px};

use crate::labels;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::story_list::LineCounts;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const HEIGHT: f32 = 36.;
pub const ROW_HEIGHT: f32 = 32.;
const ROW: &str = "file-row";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileNote {
    Counts(LineCounts),
    WorkingOnIt(String),
}

pub fn file_header(repo: &str, path: SharedString, note: Option<FileNote>, cx: &App) -> Div {
    header(repo, cx)
        .child(path_text(path, cx))
        .children(note.map(|note| file_note(note, cx)))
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
        .child(repo_badge(repo, BadgeSize::Medium, cx))
        .child(path_text(path, cx).group_hover(ROW, move |path| path.text_color(text)))
        .children(note.map(|note| file_note(note, cx)))
}

fn header(repo: &str, cx: &App) -> Div {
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
        .child(repo_badge(repo, BadgeSize::Medium, cx))
}

pub fn path_text(path: SharedString, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w(px(80.))
        .truncate()
        .text_role(TextRole::Mono, cx)
        .text_color(hsla(cx.palette().text_soft))
        .child(path)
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
