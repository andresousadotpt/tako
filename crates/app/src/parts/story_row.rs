use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Styled, div, px};
use tako_protocol::story::{Why, WhyFrom};

use crate::labels;
use crate::parts::dropdown::CHEVRON;
use crate::parts::file_header::{FileNote, HEIGHT, file_note, path_text};
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::story_order::Section;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const CLOSED: &str = "›";
const SPACE_ABOVE_A_HEADING: f32 = 14.;
const WHY_LINE_HEIGHT: f32 = 20.;
const SPACE_BEFORE_THE_MARK: f32 = 16.;
const ARROW_WIDTH: f32 = 11.;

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

pub fn why_row(number: usize, whys: &[Why], cx: &App) -> Div {
    let is_your_prompt = |why: &Why| why.from == WhyFrom::Prompt;
    let are_all_your_prompt = whys.iter().all(is_your_prompt);
    let lines = whys.iter().enumerate().map(|(place, why)| {
        let mark =
            (is_your_prompt(why) && !are_all_your_prompt).then(|| mark_on_the_line(place, cx));
        why_line(place, why, cx).children(mark)
    });
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .w_full()
        .px_4()
        .pt(px(SPACE_ABOVE_A_HEADING))
        .bg(hsla(cx.palette().background))
        .child(
            div()
                .flex()
                .justify_between()
                .child(heading(number, Section::Why, cx))
                .children(
                    are_all_your_prompt.then(|| from_your_prompt("why-mark".to_string(), cx)),
                ),
        )
        .child(div().children(lines))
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
    note: Option<FileNote>,
    is_open: bool,
    cx: &App,
) -> Div {
    row(repo, cx)
        .child(path_text(path, cx))
        .children(note.map(|note| file_note(note, cx)))
        .child(arrow(is_open, cx))
}

fn heading(number: usize, section: Section, cx: &App) -> Div {
    div()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::story_heading(number, section))
}

fn from_your_prompt(name: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::FROM_YOUR_PROMPT)
        .debug_selector(|| name)
}

fn mark_on_the_line(place: usize, cx: &App) -> Div {
    from_your_prompt(format!("why-mark-{place}"), cx)
        .flex_none()
        .self_start()
        .ml(px(SPACE_BEFORE_THE_MARK))
        .line_height(px(WHY_LINE_HEIGHT))
}

fn why_line(place: usize, why: &Why, cx: &App) -> Div {
    let badge = why.repo.as_ref().map(|repo| {
        div()
            .pt(px(2.))
            .pr_2()
            .child(repo_badge(&repo.0, BadgeSize::Medium, cx))
    });
    let line = match badge {
        Some(badge) => div().flex().pb(px(6.)).child(badge),
        None => div().flex(),
    };
    line.child(
        div()
            .flex_1()
            .min_w_0()
            .text_role(TextRole::Body, cx)
            .line_height(px(WHY_LINE_HEIGHT))
            .text_color(hsla(cx.palette().text))
            .child(why.text.clone())
            .debug_selector(move || format!("why-text-{place}")),
    )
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
        .child(repo_badge(repo, BadgeSize::Medium, cx))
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
