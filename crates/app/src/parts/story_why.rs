use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div, px};
use tako_protocol::storage::RepoId;
use tako_protocol::story::Why;

use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::parts::story_row::{SPACE_ABOVE_A_HEADING, heading};
use crate::story_order::Section;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::why_lines::{self, WhyLine};

const LINE_HEIGHT: f32 = 20.;
const SPACE_BEFORE_THE_MARK: f32 = 16.;
const MOST_BADGES_NEXT_TO_THE_TEXT: usize = 3;
const BADGE_SIDE: f32 = BadgeSize::Medium.side();
const SPACE_BETWEEN_BADGES: f32 = 4.;
const SPACE_AFTER_THE_BADGES: f32 = 8.;

pub fn why_row(number: usize, whys: &[Why], cx: &App) -> Div {
    let lines = why_lines::of(whys);
    let shared_mark = mark_of_all(&lines);
    let heading_mark = shared_mark.map(|text| mark(text, "why-mark".to_string(), cx));
    let badges_width = badges_width(&lines);
    let shown = lines.iter().enumerate().map(|(place, line)| {
        let mark = line
            .mark()
            .filter(|_| shared_mark.is_none())
            .map(|text| mark_on_the_line(text, place, cx));
        why_line(place, line, badges_width, mark, cx)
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
                .children(heading_mark),
        )
        .child(div().children(shown))
}

fn mark_of_all(lines: &[WhyLine]) -> Option<&'static str> {
    let first = lines.first()?.mark()?;
    lines
        .iter()
        .all(|line| line.mark() == Some(first))
        .then_some(first)
}

fn badges_width(lines: &[WhyLine]) -> f32 {
    let next_to_the_text = lines.iter().filter(|line| !has_its_own_badge_line(line));
    let most = next_to_the_text.map(|line| line.repos.len()).max();
    let most = most.unwrap_or(1) as f32;
    most * (BADGE_SIDE + SPACE_BETWEEN_BADGES) - SPACE_BETWEEN_BADGES + SPACE_AFTER_THE_BADGES
}

fn has_its_own_badge_line(line: &WhyLine) -> bool {
    line.repos.len() > MOST_BADGES_NEXT_TO_THE_TEXT
}

fn why_line(place: usize, line: &WhyLine, badges_width: f32, mark: Option<Div>, cx: &App) -> Div {
    let text = why_text(place, line.shown_text(), cx);
    if line.repos.is_empty() {
        return div().flex().child(text).children(mark);
    }
    let badges = badges(place, &line.repos, cx);
    if has_its_own_badge_line(line) {
        let first_line = div().flex().child(badges.flex_1().min_w_0()).children(mark);
        return div()
            .pb(px(6.))
            .child(first_line.pb(px(2.)))
            .child(div().flex().pl(px(badges_width)).child(text));
    }
    div()
        .flex()
        .pb(px(6.))
        .child(badges.flex_none().w(px(badges_width)))
        .child(text)
        .children(mark)
}

fn badges(place: usize, repos: &[&RepoId], cx: &App) -> Div {
    let badge = |(number, repo): (usize, &&RepoId)| {
        repo_badge(&repo.0, BadgeSize::Medium, cx)
            .debug_selector(|| format!("why-badge-{place}-{number}"))
    };
    div()
        .flex()
        .flex_wrap()
        .gap(px(SPACE_BETWEEN_BADGES))
        .py(px((LINE_HEIGHT - BADGE_SIDE) / 2.))
        .children(repos.iter().enumerate().map(badge))
}

fn why_text(place: usize, text: String, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .text_role(TextRole::Body, cx)
        .line_height(px(LINE_HEIGHT))
        .text_color(hsla(cx.palette().text))
        .child(text)
        .debug_selector(|| format!("why-text-{place}"))
}

fn mark_on_the_line(text: &'static str, place: usize, cx: &App) -> Div {
    mark(text, format!("why-mark-{place}"), cx)
        .flex_none()
        .self_start()
        .ml(px(SPACE_BEFORE_THE_MARK))
        .line_height(px(LINE_HEIGHT))
}

fn mark(text: &'static str, name: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
        .debug_selector(|| name)
}
