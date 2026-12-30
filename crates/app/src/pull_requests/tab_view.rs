use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::{Icon, IconName};
use tako_protocol::pull_request::FailedCheck;
use tako_terminal::{address_to_open, visible};

use super::tab::{ChecksLine, PullRequestRow, RowState};
use crate::labels::push;
use crate::parts::button::NamedButton;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::parts::working::working;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROW: &str = "pull-request-row";
const MARK_WIDTH: f32 = 19.;
const MARK: f32 = 12.;

pub fn pull_requests_tab(rows: Vec<PullRequestRow>, cx: &App) -> AnyElement {
    let rows = rows.into_iter().map(|row| pull_request(row, cx));
    div()
        .id("pull-requests")
        .debug_selector(|| "pull-requests".to_string())
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(rows)
        .into_any_element()
}

fn pull_request(row: PullRequestRow, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let url = row.url;
    let selector = format!("pull-request-{}", row.repo.0);
    let (state, color) = match row.state {
        RowState::Open => (push::OPEN.to_string(), palette.success),
        RowState::Ended(how) => (how, palette.muted),
    };
    div()
        .id(SharedString::from(url.clone()))
        .button_named(visible(&row.title))
        .debug_selector(move || selector)
        .group(ROW)
        .flex()
        .items_start()
        .gap_2()
        .px_4()
        .py(px(12.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .cursor_pointer()
        .hover(move |row| row.bg(hover))
        .on_click(move |_, _, cx| open(&url, cx))
        .child(repo_badge(&row.repo.0, BadgeSize::Medium, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_role(TextRole::Label, cx)
                                .text_color(hsla(palette.text))
                                .child(visible(&row.title)),
                        )
                        .child(state_or_link(state, color, row.open_it, cx)),
                )
                .child(
                    div()
                        .truncate()
                        .text_role(TextRole::MonoSmall, cx)
                        .font_weight(FontWeight::NORMAL)
                        .text_color(hsla(palette.muted))
                        .child(visible(&row.place)),
                )
                .children(row.checks.map(|line| checks(line, cx))),
        )
}

fn state_or_link(state: String, color: Color, open_it: String, cx: &App) -> Div {
    let text = |text: String, color: Color| {
        div()
            .text_role(TextRole::Button, cx)
            .text_color(hsla(color))
            .child(text)
    };
    div()
        .relative()
        .flex_none()
        .child(text(state, color).group_hover(ROW, |state| state.invisible()))
        .child(
            text(open_it, cx.palette().tako_blue_text)
                .absolute()
                .top_0()
                .right_0()
                .whitespace_nowrap()
                .invisible()
                .group_hover(ROW, |link| link.visible()),
        )
}

fn checks(line: ChecksLine, cx: &App) -> Div {
    let palette = cx.palette();
    match line {
        ChecksLine::NoChecks => said(push::NO_CHECKS.to_string(), palette.muted, cx),
        ChecksLine::Passed(text) => {
            marked(icon(IconName::Check, palette.success)).child(said(text, palette.muted, cx))
        }
        ChecksLine::Running(text) => {
            marked(working(cx)).child(said(text, palette.tako_blue_text, cx))
        }
        ChecksLine::Failed { text, first, more } => {
            let links = first
                .into_iter()
                .enumerate()
                .map(|(place, check)| failed_check(place, check, cx));
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(marked(icon(IconName::Close, palette.error)).child(said(
                    text,
                    palette.error,
                    cx,
                )))
                .children(links)
                .children(more.map(|more| said(more, palette.muted, cx).pl(px(MARK_WIDTH))))
        }
    }
}

fn marked(mark: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .child(div().flex_none().w(px(MARK_WIDTH)).child(mark))
}

fn icon(name: IconName, color: Color) -> Icon {
    Icon::new(name).size(px(MARK)).text_color(hsla(color))
}

fn said(text: String, color: Color, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(text)
}

fn failed_check(place: usize, check: FailedCheck, cx: &App) -> AnyElement {
    let line = div().flex().pl(px(MARK_WIDTH));
    let name = visible(&check.name);
    let Some(url) = check.url else {
        return line
            .child(said(name, cx.palette().muted, cx).truncate())
            .into_any_element();
    };
    let link = said(push::with_an_arrow(&name), cx.palette().tako_blue_text, cx)
        .id(("failed-check", place))
        .button_named(name.clone())
        .debug_selector(move || format!("failed-check-{place}"))
        .min_w_0()
        .truncate()
        .hover(|link| link.underline())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            open(&url, cx);
        });
    line.child(link).into_any_element()
}

fn open(url: &str, cx: &mut App) {
    if let Some(address) = address_to_open(url) {
        cx.open_url(&address);
    }
}
