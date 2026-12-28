use gpui::{
    Anchor, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, anchored, deferred, div, px,
};
use tako_protocol::practice::{ItemSource, ReadThis};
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
const READ_THIS_WIDTH: f32 = 330.;
const SOURCE_WIDTH: f32 = 390.;
const TALLEST_CODE: f32 = 320.;

impl PracticePage {
    pub(super) fn popover(&self, card: &Card, cx: &Context<PracticePage>) -> Option<Div> {
        let (width, content) = match card.popover? {
            Popover::ReadThis => (READ_THIS_WIDTH, read_this(&card.item.read_this, cx)),
            Popover::Source => (SOURCE_WIDTH, source(card, cx)?),
        };
        let shown = raised(10., cx)
            .id("practice-popover")
            .debug_selector(|| "practice-popover".to_string())
            .occlude()
            .flex_col()
            .w(px(width))
            .px(px(13.))
            .py(px(12.))
            .on_mouse_down_out(cx.listener(|page, _, _, cx| page.close_popovers(cx)))
            .child(content);
        let shown = anchored()
            .anchor(Anchor::BottomLeft)
            .snap_to_window_with_margin(px(WINDOW_MARGIN))
            .child(shown);
        let place = div().absolute().left(px(44.)).bottom(px(GAP));
        Some(place.child(deferred(shown).with_priority(PRIORITY)))
    }
}

fn read_this(pages: &[ReadThis], cx: &Context<PracticePage>) -> Div {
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

fn link(place: usize, page: &ReadThis, cx: &Context<PracticePage>) -> Stateful<Div> {
    let palette = cx.palette();
    let url = page.url.clone();
    let address = labels::address(&visible(&page.url));
    text_button(div().id(("read-this-page", place)), cx)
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

fn source(card: &Card, cx: &Context<PracticePage>) -> Option<Div> {
    let ItemSource::Lines {
        path,
        lines,
        commit,
    } = &card.item.source
    else {
        return None;
    };
    let palette = cx.palette();
    let repo = card.item.item.repo.as_ref();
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
    let text = match card.source.as_ref()? {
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

fn numbered(text: &str, first: usize, cx: &Context<PracticePage>) -> Div {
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
