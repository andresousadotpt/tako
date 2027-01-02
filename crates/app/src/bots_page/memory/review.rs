use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use tako_protocol::bot::BotRunState;

use super::waiting::Whose;
use super::{known, labels};
use crate::bots_page::labels as page_labels;
use crate::bots_page::{BotsPage, is_in};
use crate::pull_requests::draw::{blue_text, note};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FACTS: f32 = 560.;
const HISTORY: f32 = 532.;

impl BotsPage {
    pub(in crate::bots_page) fn open_the_review(&mut self, cx: &mut Context<BotsPage>) {
        self.reviews_memory = true;
        self.read_memory(cx);
        cx.notify();
    }

    pub(in crate::bots_page) fn close_the_review(&mut self, cx: &mut Context<BotsPage>) {
        self.reviews_memory = false;
        self.memory.close();
        cx.notify();
    }

    pub(in crate::bots_page) fn facts_line(&self, cx: &Context<BotsPage>) -> Option<Stateful<Div>> {
        let waiting = self.memory.of_all.waiting.len();
        if waiting == 0 {
            return None;
        }
        let palette = cx.palette();
        let label = labels::wait_for_you(waiting);
        let line = div()
            .id("facts-wait")
            .debug_selector(|| "facts-wait".to_string())
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .mx(px(13.))
            .mb(px(8.))
            .px(px(11.))
            .py(px(7.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.soon_border))
            .bg(hsla(palette.soon_box))
            .child(note(label, palette.soon, cx).text_role(TextRole::Button, cx))
            .child(
                blue_text("review-the-facts", crate::labels::REVIEW, cx)
                    .on_click(cx.listener(|page, _, _, cx| page.open_the_review(cx))),
            );
        Some(line)
    }

    pub(in crate::bots_page) fn review_page(
        &self,
        narrow: bool,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let back = blue_text("close-the-review", page_labels::BACK, cx)
            .on_click(cx.listener(|page, _, _, cx| page.close_the_review(cx)));
        let head = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .child(back)
            .child(
                div()
                    .text_role(TextRole::Title, cx)
                    .text_color(hsla(palette.text))
                    .child(page_labels::TITLE),
            )
            .child(note(labels::WHAT_THEY_LEARNED, palette.muted, cx));
        let columns = div()
            .flex()
            .gap(px(24.))
            .map(|columns| match narrow {
                true => columns.flex_col(),
                false => columns.items_start(),
            })
            .child(
                self.facts_to_review(window, cx)
                    .when(!narrow, |facts| facts.flex_1().min_w_0().max_w(px(FACTS))),
            )
            .child(self.history_and_failures(cx).when(!narrow, |history| {
                history.flex_1().min_w_0().max_w(px(HISTORY))
            }));
        div()
            .id("memory-to-review")
            .debug_selector(|| "memory-to-review".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(22.))
            .p(px(32.))
            .child(head)
            .child(columns)
    }

    fn facts_to_review(&self, window: &Window, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let waiting = &self.memory.of_all.waiting;
        let count = (!waiting.is_empty())
            .then(|| note(labels::waiting(waiting.len()), palette.soon, cx).flex_none());
        let cards = waiting.iter().enumerate();
        let cards =
            cards.map(|(place, fact)| self.waiting_card(place, fact, Whose::AllBots, window, cx));
        let cant_read = self.memory.cant_read.clone().map(|why| {
            note(why, palette.error, cx).debug_selector(|| "cant-read-memory".to_string())
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(
                        div()
                            .text_role(TextRole::SectionTitle, cx)
                            .text_color(hsla(palette.text))
                            .child(labels::REVIEW_TITLE),
                    )
                    .children(count),
            )
            .child(note(labels::WHAT_WAITS, palette.muted, cx))
            .children(cant_read)
            .children(cards)
            .when(waiting.is_empty(), |facts| {
                facts.child(
                    note(labels::NOTHING_WAITS, palette.text, cx)
                        .debug_selector(|| "nothing-waits".to_string()),
                )
            })
    }

    fn history_and_failures(&self, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let only = self.memory.only.as_ref();
        let changes = self.memory.of_all.changes.iter();
        let changes = changes.filter(|change| only.is_none_or(|only| change.bot == *only));
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(15.))
            .py(px(10.))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::HISTORY),
            )
            .child(self.whose_history(cx));
        let history = (!self.memory.of_all.changes.is_empty()).then(|| {
            known::rows(cx)
                .bg(hsla(palette.subtle))
                .child(head)
                .children(self.changes(changes, Whose::AllBots, cx))
        });
        let bots = self.list.iter().flat_map(|list| &list.bots);
        let failed = bots.filter(|bot| is_in(bot, BotRunState::Failed));
        let failed = failed.filter_map(|bot| Some(self.failed_line(bot, bot.newest.as_ref()?, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(history)
            .children(failed)
    }
}
