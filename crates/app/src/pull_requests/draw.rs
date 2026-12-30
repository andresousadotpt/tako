use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, ClipboardItem, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::{Icon, IconName};
use tako_protocol::storage::RepoId;
use tako_terminal::{address_to_open, visible};

use crate::labels::push;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::hover_text::hover_text;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::parts::working::working;
use crate::pull_requests::card::{
    Block, Link, RepoMark, RepoRow, RepoState, ReviewLine, SecretRow, ToldTone,
};
use crate::pull_requests::flow::PlainTextToken;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TALLEST_BOX: f32 = 220.;
const MARK_WIDTH: f32 = 14.;
const LINE: f32 = 18.;

pub fn card(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .pt(px(13.))
        .pb(px(14.))
        .px(px(14.))
        .rounded_t(px(13.))
        .border_b_1()
        .border_color(hsla(cx.palette().border))
        .bg(hsla(cx.palette().background))
}

pub fn title_row(title: String, tone: ToldTone, cx: &App) -> Div {
    let palette = cx.palette();
    let (dot, text) = match tone {
        ToldTone::NeedsYou => (palette.soon, palette.text),
        ToldTone::Failed => (palette.error, palette.error),
        ToldTone::Working => (palette.tako_blue_text, palette.text),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_none().size(px(8.)).rounded_full().bg(hsla(dot)))
        .child(
            div()
                .debug_selector(|| "push-card-title".to_string())
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(text))
                .child(title),
        )
}

pub fn note(text: impl Into<SharedString>, color: Color, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(text.into())
}

pub fn notes() -> Div {
    div().flex().flex_col().gap(px(7.))
}

pub fn name_of_a_row(name: &str, color: Color, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(26.))
        .pl(px(9.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(color))
        .child(name.to_string())
}

pub fn main_button(id: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    button(id, label, ButtonKind::Primary, cx).debug_selector(move || id.to_string())
}

pub fn gray_button(id: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    button(id, label, ButtonKind::Disabled, cx)
        .debug_selector(move || id.to_string())
        .text_role(TextRole::Button, cx)
}

pub fn other_button(id: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    button(id, label, ButtonKind::Secondary, cx)
        .debug_selector(move || id.to_string())
        .border_color(hsla(cx.palette().border_strong))
}

pub fn buttons() -> Div {
    div().flex().items_center().gap_2()
}

pub fn link(link: Link, cx: &App) -> impl IntoElement {
    let address = link.address;
    blue_text("push-card-link", link.text, cx)
        .pl_1()
        .on_click(move |_, _, cx| cx.open_url(address))
}

pub fn blue_text(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let (id, text) = (id.into(), text.into());
    let selector = id.to_string();
    text_button(div().id(id), text.clone(), cx)
        .debug_selector(move || selector)
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(text)
}

pub fn why_it_cant_be_in(why: &str, link: Stateful<Div>, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .child(note(why.to_string(), cx.palette().muted, cx))
        .child(link)
}

pub fn review_line(worktree: &Path, line: &ReviewLine, included: bool, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let (text, role, color) = match line {
        ReviewLine::Branch(text) => (text, TextRole::MonoSmall, palette.muted),
        ReviewLine::Files(text)
        | ReviewLine::NewCommits(text)
        | ReviewLine::GoesInto(text)
        | ReviewLine::OpensANewPr(text)
        | ReviewLine::OpensAMergeRequest(text) => (text, TextRole::Detail, palette.muted),
        ReviewLine::LeftOut => {
            return note(push::YOU_LEFT_IT_OUT, palette.muted, cx)
                .line_height(px(15.))
                .into_any_element();
        }
        ReviewLine::Warning(text) | ReviewLine::LargeFiles(text) => {
            (text, TextRole::Detail, palette.soon)
        }
        ReviewLine::Elsewhere { goes_to, not } => {
            let color = if included {
                palette.soon
            } else {
                palette.faint
            };
            return goes_elsewhere(goes_to, not, color, cx).into_any_element();
        }
        ReviewLine::CantBeIn { why, .. } => (why, TextRole::Detail, palette.muted),
    };
    let color = if included { color } else { palette.faint };
    let shown = div()
        .text_role(role, cx)
        .line_height(px(15.))
        .text_color(hsla(color))
        .child(text.clone());
    if !matches!(line, ReviewLine::LargeFiles(_)) {
        return shown.into_any_element();
    }
    let id = SharedString::from(format!("large-files-{}", worktree.display()));
    div()
        .flex()
        .child(
            shown
                .id(id)
                .debug_selector(|| "large-files".to_string())
                .tooltip(hover_text(push::LARGE_FILES)),
        )
        .into_any_element()
}

fn goes_elsewhere(goes_to: &str, not: &str, color: Color, cx: &App) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(3.))
        .gap_y(px(2.))
        .text_role(TextRole::Detail, cx)
        .line_height(px(15.))
        .text_color(hsla(color))
        .child(div().max_w_full().child(goes_to.to_string()))
        .child(div().max_w_full().child(not.to_string()))
}

fn code_box(id: &'static str, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .max_h(px(TALLEST_BOX))
        .overflow_y_scroll()
        .px(px(10.))
        .py(px(7.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.sidebar))
}

fn mono_line(text: String, role: TextRole, color: Color, cx: &App) -> Div {
    div()
        .flex_none()
        .text_role(role, cx)
        .line_height(px(LINE))
        .text_color(hsla(color))
        .child(text)
}

pub fn block(place: usize, block: &Block, cx: &App) -> AnyElement {
    let palette = cx.palette();
    match block {
        Block::Repos(rows) => code_box("push-repos", cx)
            .gap_2()
            .py(px(8.))
            .children(rows.iter().map(|row| repo_row(row, cx)))
            .into_any_element(),
        Block::Output { first, rest } => {
            let has_a_command = first.is_some();
            let rest_role = if has_a_command {
                (TextRole::Mono, palette.text)
            } else {
                (TextRole::MonoSmall, palette.label)
            };
            code_box("push-output", cx)
                .children(
                    first
                        .clone()
                        .map(|first| mono_line(first, TextRole::MonoSmall, palette.label, cx)),
                )
                .children(
                    rest.lines()
                        .map(|line| mono_line(line.to_string(), rest_role.0, rest_role.1, cx)),
                )
                .into_any_element()
        }
        Block::Places { you_saw, now } => code_box("push-places", cx)
            .children(
                you_saw
                    .clone()
                    .map(|text| mono_line(text, TextRole::MonoSmall, palette.label, cx)),
            )
            .children(
                now.clone()
                    .map(|text| mono_line(text, TextRole::MonoSmall, palette.text, cx)),
            )
            .into_any_element(),
        Block::Secrets(rows) => {
            let shows_the_repos = rows.len() > 1;
            code_box("push-secrets", cx)
                .gap(px(5.))
                .children(rows.iter().map(|row| secret_row(row, shows_the_repos, cx)))
                .into_any_element()
        }
        Block::Command(command) => sign_in_command(place, command.clone(), cx).into_any_element(),
    }
}

pub fn sign_in_command(place: usize, command: String, cx: &App) -> impl IntoElement {
    code_box("push-command", cx)
        .flex_row()
        .items_center()
        .gap_2()
        .py(px(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(cx.palette().text))
                .child(visible(&command)),
        )
        .child(
            blue_text(("copy-the-command", place), push::COPY, cx)
                .debug_selector(|| "copy-the-command".to_string())
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(command.clone()))
                }),
        )
}

pub fn token_in_plain_text(token: &PlainTextToken, cx: &App) -> Div {
    let palette = cx.palette();
    let command = token.sign_in.clone();
    let copy = blue_text(
        SharedString::from(format!("copy-the-sign-in-{}", token.host)),
        push::COPY_COMMAND,
        cx,
    )
    .debug_selector(|| "copy-the-sign-in".to_string())
    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(command.clone())));
    notes()
        .debug_selector(|| "token-in-plain-text".to_string())
        .child(note(
            push::keeps_your_token_in_plain_text(&token.cli, &token.host),
            palette.soon,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(9.))
                .child(note(
                    push::move_it_to_the_keychain(&token.sign_in),
                    palette.muted,
                    cx,
                ))
                .child(copy),
        )
}

fn secret_row(row: &SecretRow, shows_the_repo: bool, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap(px(10.))
        .when(shows_the_repo, |line| {
            line.child(repo_badge(&row.repo.0, BadgeSize::Medium, cx).mt(px(1.)))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(mono_line(
                    row.place.clone(),
                    TextRole::MonoSmall,
                    palette.label,
                    cx,
                ))
                .child(mono_line(
                    row.line.clone(),
                    TextRole::Mono,
                    palette.text,
                    cx,
                )),
        )
}

fn repo_row(row: &RepoRow, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .min_h(px(16.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(MARK_WIDTH))
                .child(mark(row.mark, cx)),
        )
        .child(
            div()
                .flex_none()
                .pl(px(6.))
                .child(repo_badge(&row.repo.0, BadgeSize::Medium, cx)),
        )
        .child(
            div()
                .flex_none()
                .pl(px(10.))
                .text_role(TextRole::Body, cx)
                .text_color(hsla(cx.palette().text))
                .child(name_of_repo(&row.repo, cx)),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .justify_end()
                .pl_4()
                .child(state(&row.repo, row.mark, &row.state, cx)),
        )
}

fn mark(mark: RepoMark, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let icon = |name: IconName, color: Color| {
        Icon::new(name)
            .size(px(MARK_WIDTH))
            .text_color(hsla(color))
            .into_any_element()
    };
    match mark {
        RepoMark::Done => icon(IconName::Check, palette.success),
        RepoMark::Failed => icon(IconName::Close, palette.error),
        RepoMark::Working => working(cx).into_any_element(),
        RepoMark::Waits => div()
            .size(px(8.))
            .rounded_full()
            .border(px(1.3))
            .border_color(hsla(palette.muted))
            .into_any_element(),
    }
}

fn state(repo: &RepoId, mark: RepoMark, state: &RepoState, cx: &App) -> AnyElement {
    let palette = cx.palette();
    match state {
        RepoState::Said(text) => {
            let color = match mark {
                RepoMark::Working => palette.tako_blue_text,
                RepoMark::Failed => palette.error,
                RepoMark::Done | RepoMark::Waits => palette.muted,
            };
            note(text.clone(), color, cx).into_any_element()
        }
        RepoState::Output(text) => div()
            .text_role(TextRole::MonoSmall, cx)
            .font_weight(FontWeight::NORMAL)
            .text_color(hsla(palette.error))
            .child(text.clone())
            .into_any_element(),
        RepoState::Ended { number, how } => div()
            .text_role(TextRole::Button, cx)
            .text_color(hsla(palette.error))
            .child(push::has_ended(*number, *how))
            .into_any_element(),
        RepoState::Opened { number, url } => {
            let url = url.clone();
            let id = SharedString::from(format!("open-{url}"));
            let selector = format!("open-pull-request-{}", repo.0);
            blue_text(id, push::number_with_an_arrow(*number), cx)
                .debug_selector(move || selector)
                .on_click(move |_, _, cx| {
                    if let Some(address) = address_to_open(&url) {
                        cx.open_url(&address);
                    }
                })
                .into_any_element()
        }
    }
}
