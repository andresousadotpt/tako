use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::storage::FileError;
use tako_terminal::visible;

use super::{Card, PracticePage, today};
use crate::labels::practice as labels;
use crate::pages::{EmptyState, Page};
use crate::parts::button::text_button;
use crate::sidebar;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 32.;
const GAP: f32 = 12.;
const NARROWEST_CARD: f32 = 270.;

impl Render for PracticePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<PracticePage>) -> impl IntoElement {
        if let Some(drill) = self.the_open_drill(window, cx) {
            return drill;
        }
        let shown: Vec<&Card> = self.cards.iter().filter(|card| self.shows(card)).collect();
        let is_empty = shown.is_empty() && self.list.broken.is_empty();
        let body = if is_empty {
            self.nothing_ready(cx).into_any_element()
        } else {
            self.grid(&shown, window, cx)
        };
        let trouble = self.cant_list.clone().map(|text| {
            div()
                .debug_selector(|| "cant-list-practice".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().error))
                .child(text)
        });
        div()
            .debug_selector(|| "practice-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .pt(px(28.))
            .gap(px(18.))
            .child(self.head(cx).px(px(PADDING)))
            .children(trouble.map(|trouble| trouble.px(px(PADDING))))
            .children(self.has_list.then_some(body))
            .into_any_element()
    }
}

impl PracticePage {
    fn head(&self, cx: &Context<PracticePage>) -> Div {
        let palette = cx.palette();
        let open = self
            .cards
            .iter()
            .filter(|card| self.shows(card) && card.is_open());
        let open = open.count();
        let line = match open {
            0 if self.cards.is_empty() => None,
            0 => Some(labels::nothing_ready(self.list.next.as_deref(), today())),
            open => Some(labels::ready(open)),
        };
        let line = line.map(|line| {
            div()
                .debug_selector(|| "practice-ready".to_string())
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(line)
        });
        div()
            .flex()
            .flex_none()
            .items_start()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .child(
                        div()
                            .text_role(TextRole::Title, cx)
                            .text_color(hsla(palette.text))
                            .child(labels::TITLE),
                    )
                    .children(line),
            )
            .child(self.filter(cx))
    }

    fn grid(&self, shown: &[&Card], window: &Window, cx: &Context<PracticePage>) -> AnyElement {
        let width = f32::from(window.viewport_size().width) - sidebar::WIDTH - 2. * PADDING;
        let broken = self.list.broken.iter().map(|error| broken_file(error, cx));
        let cards = shown.iter().map(|card| self.draw(card, window, cx));
        div()
            .id("practice-cards")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(PADDING))
            .pb(px(PADDING))
            .child(
                div().flex().flex_col().gap(px(GAP)).children(broken).child(
                    div()
                        .grid()
                        .grid_cols(columns(width))
                        .gap(px(GAP))
                        .children(cards),
                ),
            )
            .into_any_element()
    }

    fn nothing_ready(&self, cx: &Context<PracticePage>) -> Div {
        let palette = cx.palette();
        let next = self.list.next.as_deref();
        let never = Page::Practice.empty_state().filter(|_| next.is_none());
        let (title, body) = match never {
            Some(EmptyState { title, body }) => (title.to_string(), body),
            None => (
                labels::nothing_ready(next, today()),
                labels::WHERE_ITEMS_COME_FROM,
            ),
        };
        div()
            .debug_selector(|| "nothing-ready".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_2()
            .pb(px(80.))
            .child(
                div()
                    .text_role(TextRole::Heading, cx)
                    .text_color(hsla(palette.text))
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(body),
            )
    }
}

fn columns(width: f32) -> u16 {
    let fitting = ((width + GAP) / (NARROWEST_CARD + GAP)).floor();
    (1..=8)
        .rev()
        .find(|count| f32::from(*count) <= fitting)
        .unwrap_or(1)
}

fn broken_file(error: &FileError, cx: &Context<PracticePage>) -> Div {
    let palette = cx.palette();
    let name = error.path.file_name().unwrap_or_default();
    let name = visible(&name.to_string_lossy());
    let path = error.path.clone();
    let selector = format!("open-{name}");
    let open = text_button(div().id(selector.clone()), labels::OPEN_THE_FILE, cx)
        .debug_selector(move || selector)
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(palette.tako_blue_text))
        .on_click(move |_, _, cx| cx.open_with_system(&path))
        .child(labels::OPEN_THE_FILE);
    line_in_the_grid(cx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.soon))
                .child(labels::cant_read(
                    &name,
                    error.line,
                    &visible(&error.message),
                )),
        )
        .child(open)
}

pub(super) fn line_in_the_grid(cx: &Context<PracticePage>) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(44.))
        .px(px(16.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.fill))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_has_as_many_columns_as_fit() {
        assert_eq!(columns(1116.), 4);
        assert_eq!(columns(1115.), 3);
        assert_eq!(columns(200.), 1);
        assert_eq!(columns(4000.), 8);
    }
}
