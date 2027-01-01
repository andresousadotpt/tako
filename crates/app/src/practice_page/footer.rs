use gpui::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::practice::{Asks, ItemSource, SetAside};
use tako_terminal::visible;

use super::card::id_of;
use super::view::line_in_the_grid;
use super::{Card, Popover, PracticePage};
use crate::labels::practice as labels;
use crate::parts::button::text_button;
use crate::parts::menu::opens_a_menu;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl PracticePage {
    pub(super) fn footer(&self, card: &Card, cx: &Context<PracticePage>) -> Div {
        let item = &card.item;
        let badge = item.item.repo.as_ref();
        let badge = badge.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
        let source = match &item.source {
            ItemSource::Lines { path, .. } => labels::short_path(&visible(path)),
            ItemSource::Page { url } => labels::address(&visible(url)),
            ItemSource::Command { command } => visible(command),
        };
        let has_a_source = !matches!(item.source, ItemSource::Command { .. });
        let shown = div().min_w_0().truncate().child(source.clone());
        let source = if has_a_source {
            self.opens(
                card,
                ("practice-source", source.clone()),
                Popover::Source,
                cx,
            )
            .min_w_0()
            .child(shown)
            .into_any_element()
        } else {
            shown.into_any_element()
        };
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(cx.palette().muted))
            .children(badge)
            .child(div().flex().flex_1().min_w_0().child(source))
            .child(
                self.opens(
                    card,
                    ("practice-read-this", labels::READ_THIS),
                    Popover::ReadThis,
                    cx,
                )
                .flex_none()
                .child(labels::READ_THIS),
            )
            .child(self.puts_aside(card, "too-hard", labels::TOO_HARD, SetAside::TooHard, cx))
            .child(self.puts_aside(card, "flag", labels::FLAG, SetAside::Flagged, cx))
            .children(self.popover(card, cx))
    }

    pub(super) fn opens(
        &self,
        card: &Card,
        (part, name): (&'static str, impl Into<SharedString>),
        popover: Popover,
        cx: &Context<PracticePage>,
    ) -> Stateful<Div> {
        let item = card.item.item.clone();
        opens_a_menu(
            action(id_of(part, &card.item), name, hover_color(card, cx), cx),
            card.popover == Some(card.what_opens(popover)),
            cx.listener(move |page, _, _, cx| page.show_popover(&item, popover, cx)),
            cx.listener(|page, _, _, cx| page.close_popovers(cx)),
        )
    }

    fn puts_aside(
        &self,
        card: &Card,
        part: &'static str,
        text: &'static str,
        to: SetAside,
        cx: &Context<PracticePage>,
    ) -> Stateful<Div> {
        let item = card.item.item.clone();
        action(id_of(part, &card.item), text, hover_color(card, cx), cx)
            .flex_none()
            .on_click(cx.listener(move |page, _, _, cx| page.set_aside(&item, to, cx)))
            .child(text)
    }

    pub(super) fn aside(&self, card: &Card, to: SetAside, cx: &Context<PracticePage>) -> Div {
        let palette = cx.palette();
        let text = match to {
            SetAside::Flagged => labels::IS_FLAGGED,
            SetAside::TooHard | SetAside::Back { .. } => labels::WAITS_FOR_A_LEARNING_SESSION,
        };
        let item = card.item.item.clone();
        let has_changed = card.item.has_changed;
        let undo = action(id_of("undo", &card.item), labels::UNDO, palette.text, cx)
            .flex_none()
            .text_role(TextRole::Button, cx)
            .text_color(hsla(palette.tako_blue_text))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.set_aside(&item, SetAside::Back { has_changed }, cx)
            }))
            .child(labels::UNDO);
        let line = line_in_the_grid(cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(text),
            )
            .child(undo);
        div().min_w_0().child(line)
    }
}

fn hover_color(card: &Card, cx: &Context<PracticePage>) -> Color {
    let palette = cx.palette();
    match card.item.asks {
        Asks::Drill { .. } => palette.band_text,
        _ => palette.text,
    }
}

fn action(
    id: SharedString,
    name: impl Into<SharedString>,
    hover: Color,
    cx: &Context<PracticePage>,
) -> Stateful<Div> {
    let selector = id.to_string();
    let hover = hsla(hover);
    text_button(div().id(id), name, cx)
        .debug_selector(move || selector)
        .hover(move |style| style.text_color(hover))
}
