use gpui::{
    Anchor, App, Context, Div, InteractiveElement, IntoElement, MouseDownEvent, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, Window, anchored, deferred, div, px,
};
use tako_protocol::practice::{ItemSource, PracticeItem, ReadThis};
use tako_terminal::visible;

use super::rows::{code_box, small_gray};
use super::{Card, Popover, PracticePage};
use crate::labels::practice as labels;
use crate::parts::button::text_button;
use crate::parts::raised::raised;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const GAP: f32 = 24.;
const WINDOW_MARGIN: f32 = 8.;
const PRIORITY: usize = 200;
pub const READ_THIS_WIDTH: f32 = 330.;
pub const SOURCE_WIDTH: f32 = 390.;
const TALLEST_CODE: f32 = 320.;

impl PracticePage {
    pub(super) fn popover(&self, card: &Card, cx: &Context<PracticePage>) -> Option<Div> {
        let (width, content) = match card.popover? {
            Popover::ReadThis => (READ_THIS_WIDTH, read_this(&card.item.read_this, cx)),
            Popover::Source => {
                let text = card.source.as_ref()?.as_deref();
                (SOURCE_WIDTH, source(&card.item, text, cx)?)
            }
        };
        let closes = cx.listener(|page, _, _, cx| page.close_popovers(cx));
        Some(popover(width, content, closes, cx))
    }
}

pub fn popover(
    width: f32,
    content: Div,
    closes: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let shown = raised(10., cx)
        .id("practice-popover")
        .debug_selector(|| "practice-popover".to_string())
        .occlude()
        .flex_col()
        .w(px(width))
        .px(px(13.))
        .py(px(12.))
        .on_mouse_down_out(closes)
        .child(content);
    let shown = anchored()
        .anchor(Anchor::BottomLeft)
        .snap_to_window_with_margin(px(WINDOW_MARGIN))
        .child(shown);
    let place = div().absolute().left(px(44.)).bottom(px(GAP));
    place.child(deferred(shown).with_priority(PRIORITY))
}

pub fn read_this(pages: &[ReadThis], cx: &App) -> Div {
    let title = div()
        .text_role(TextRole::Label, cx)
        .text_color(hsla(cx.palette().text))
        .child(labels::READ_THIS);
    let pages = pages
        .iter()
        .enumerate()
        .map(|(place, page)| link(place, page, cx));
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(title)
        .children(pages)
}

fn link(place: usize, page: &ReadThis, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let url = page.url.clone();
    let address = labels::address(&visible(&page.url));
    text_button(
        div().id(("read-this-page", place)),
        visible(&page.look_for),
        cx,
    )
    .debug_selector(move || format!("read-this-page-{}", place + 1))
    .flex()
    .flex_col()
    .on_click(move |_, _, cx| cx.open_url(&url))
    .child(
        div()
            .flex()
            .gap(px(4.))
            .text_role(TextRole::Label, cx)
            .text_color(hsla(palette.tako_blue_text))
            .child(div().min_w_0().truncate().child(address))
            .child(div().flex_none().child("↗")),
    )
    .child(
        div()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.text))
            .child(visible(&page.look_for)),
    )
    .child(
        div()
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(labels::minutes(page.minutes)),
    )
}

pub fn source(item: &PracticeItem, text: Option<&str>, cx: &App) -> Option<Div> {
    let ItemSource::Lines {
        path,
        lines,
        commit,
    } = &item.source
    else {
        return None;
    };
    let palette = cx.palette();
    let repo = item.item.repo.as_ref();
    let badge = repo.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
    let head = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .children(badge)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(format!("{}  {lines}", visible(path))),
        )
        .children(commit.as_deref().map(|commit| {
            div()
                .flex_none()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(labels::commit(commit))
        }));
    let first = lines.split('-').next().and_then(|first| first.parse().ok());
    let text = match text {
        Some(text) => div()
            .id("practice-source-lines")
            .max_h(px(TALLEST_CODE))
            .overflow_y_scroll()
            .child(numbered(text, first.unwrap_or(1), cx))
            .into_any_element(),
        None => small_gray(labels::THE_CODE_IS_GONE, cx).into_any_element(),
    };
    Some(div().flex().flex_col().gap(px(10.)).child(head).child(text))
}

fn numbered(text: &str, first: usize, cx: &App) -> Div {
    let muted = hsla(cx.palette().muted);
    let rows = text.lines().enumerate().map(|(place, line)| {
        div()
            .flex()
            .child(
                div()
                    .flex_none()
                    .w(px(32.))
                    .text_color(muted)
                    .child((first + place).to_string()),
            )
            .child(div().flex_1().min_w_0().child(visible(line)))
    });
    code_box("", cx).children(rows)
}
