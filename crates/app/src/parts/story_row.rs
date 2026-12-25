use gpui::{App, Div, ParentElement, SharedString, Stateful, Styled, div, px};

use crate::labels;
use crate::parts::dropdown::CHEVRON;
use crate::parts::file_header::{FileNote, HEIGHT, file_note, path_before};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::story_order::Section;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const CLOSED: &str = "›";
pub(super) const SPACE_ABOVE_A_HEADING: f32 = 14.;
pub const ARROW_WIDTH: f32 = 11.;

pub fn heading_row(number: usize, section: Section, cx: &App) -> Div {
    div()
        .w_full()
        .h(px(HEIGHT))
        .px_4()
        .pt(px(SPACE_ABOVE_A_HEADING))
        .bg(hsla(cx.palette().background))
        .border_b_1()
        .border_color(hsla(cx.palette().border))
        .child(heading(number, section, cx))
}

pub fn side_effect_row(repo: &str, what: SharedString, is_open: bool, cx: &App) -> Div {
    let palette = cx.palette();
    row(repo, cx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text))
                .child(what),
        )
        .child(arrow(is_open, cx))
}

pub fn side_effect_file_row(
    repo: &str,
    path: SharedString,
    pins: Vec<Stateful<Div>>,
    note: Option<FileNote>,
    is_open: bool,
    action: Option<Div>,
    cx: &App,
) -> Div {
    row(repo, cx)
        .child(path_before(&pins, path, cx))
        .children(pins)
        .children(note.map(|note| file_note(note, cx)))
        .children(action)
        .child(arrow(is_open, cx))
}

pub(super) fn heading(number: usize, section: Section, cx: &App) -> Div {
    div()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::story_heading(number, section))
}

fn row(repo: &str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(HEIGHT))
        .px_4()
        .bg(hsla(palette.background))
        .border_b_1()
        .border_color(hsla(palette.border))
        .cursor_pointer()
        .children(badge_unless_scratch(repo, BadgeSize::Medium, cx))
}

fn arrow(is_open: bool, cx: &App) -> Div {
    let arrow = div()
        .flex()
        .flex_none()
        .justify_end()
        .w(px(ARROW_WIDTH))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().muted));
    if is_open {
        arrow.pb(px(4.)).child(CHEVRON)
    } else {
        arrow.child(CLOSED)
    }
}
