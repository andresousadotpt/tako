use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, Window, div, px,
};
use tako_protocol::bot::{Bot, BotId, KnownFact};
use tako_terminal::visible;

use super::waiting::Whose;
use super::{About, Writing, labels};
use crate::bots_page::BotsPage;
use crate::parts::button::{NamedButton, is_a_stop_for_tab, text_button};
use crate::parts::field::several_lines;
use crate::pull_requests::draw::{buttons, main_button, note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 616.;
const SIDE: f32 = 15.;

impl BotsPage {
    pub(in crate::bots_page) fn memory_of(
        &self,
        bot: &Bot,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Stateful<Div> {
        let cant_read = self.memory.cant_read.clone().map(|why| {
            note(why, cx.palette().error, cx).debug_selector(|| "cant-read-memory".to_string())
        });
        let own = self.memory.of_one.as_ref().filter(|(of, _)| *of == bot.id);
        let column = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .max_w(px(WIDTH))
            .mx_auto()
            .children(cant_read);
        let column = match own.map(|(_, memory)| memory) {
            None => column,
            Some(memory)
                if memory.waiting.is_empty()
                    && memory.facts.is_empty()
                    && memory.changes.is_empty() =>
            {
                column.child(nothing_yet(cx))
            }
            Some(memory) => {
                let waiting = memory.waiting.iter().enumerate();
                let waiting = waiting
                    .map(|(place, fact)| self.waiting_card(place, fact, Whose::OneBot, window, cx));
                column
                    .when(!memory.waiting.is_empty(), |column| {
                        column.child(heading(labels::WAITS_FOR_YOU, cx))
                    })
                    .children(waiting)
                    .when(!memory.facts.is_empty(), |column| {
                        column
                            .child(heading(labels::WHAT_IT_KNOWS, cx))
                            .child(self.known_facts(&bot.id, &memory.facts, window, cx))
                    })
                    .when(!memory.changes.is_empty(), |column| {
                        column
                            .child(heading(labels::HISTORY, cx))
                            .child(rows(cx).children(self.changes(
                                memory.changes.iter(),
                                Whose::OneBot,
                                cx,
                            )))
                            .child(note(labels::HOW_IT_TIDIES, cx.palette().muted, cx))
                    })
            }
        };
        div()
            .id("bot-memory")
            .debug_selector(|| "bot-memory".to_string())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(24.))
            .child(column)
    }

    fn known_facts(
        &self,
        bot: &BotId,
        facts: &[KnownFact],
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        let shown = facts.iter().enumerate().map(|(place, fact)| {
            let about = About::Known(bot.clone(), fact.name.clone());
            let row = match self.memory.writes(&about) {
                Some(writing) => self.open_fact(bot, fact, writing, window, cx),
                None => div().child(self.fact_row(place, about, fact, cx)),
            };
            row.when(place > 0, |row| {
                row.border_t_1().border_color(hsla(cx.palette().border))
            })
        });
        rows(cx).children(shown)
    }

    fn fact_row(
        &self,
        place: usize,
        about: About,
        fact: &KnownFact,
        cx: &Context<BotsPage>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let (title, says) = match fact.stale {
            Some(_) => (palette.muted, palette.soon),
            None => (palette.text, palette.muted),
        };
        let words = (fact.description.clone(), fact.text.clone());
        let name = visible(&fact.description);
        is_a_stop_for_tab(div().id(("fact", place)).button_named(name.clone()))
            .debug_selector(move || format!("fact-{place}"))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(SIDE))
            .py(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(move |page, _, window, cx| {
                page.write(about.clone(), words.clone(), window, cx)
            }))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_role(TextRole::Label, cx)
                            .text_color(hsla(title))
                            .child(name),
                    )
                    .child(note(labels::used(fact, &self.now()), palette.faint, cx).flex_none()),
            )
            .child(note(labels::what_it_says(fact), says, cx).truncate())
    }

    fn open_fact(
        &self,
        bot: &BotId,
        fact: &KnownFact,
        writing: &Writing,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        let palette = cx.palette();
        let trouble = self.memory.trouble_with(&writing.about);
        let (saved, forgotten) = (fact.clone(), fact.clone());
        let (of, bot) = (bot.clone(), bot.clone());
        let save = main_button("save-the-fact", labels::SAVE, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.save_fact(of.clone(), &saved, cx)));
        let cancel = other_button("close-the-fact", labels::CANCEL, cx)
            .on_click(cx.listener(|page, _, _, cx| page.stop_writing(cx)));
        let forget = text_button(div().id("forget-the-fact"), labels::FORGET, cx)
            .debug_selector(|| "forget-the-fact".to_string())
            .text_role(TextRole::Button, cx)
            .text_color(hsla(palette.error))
            .child(labels::FORGET)
            .on_click(cx.listener(move |page, _, _, cx| page.forget(bot.clone(), &forgotten, cx)));
        let head = div()
            .flex()
            .items_baseline()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&fact.description)),
            )
            .child(note(labels::learned(fact, &self.now()), palette.faint, cx).flex_none());
        let stale = fact.stale.as_ref();
        let stale = stale.map(|_| note(labels::what_it_says(fact), palette.soon, cx));
        div()
            .debug_selector(|| "open-fact".to_string())
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(SIDE))
            .py(px(12.))
            .child(head)
            .children(stale)
            .child(several_lines("text-of-the-fact", &writing.text, window, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(buttons().child(save).child(cancel))
                    .child(forget),
            )
            .children(trouble.map(|why| {
                note(visible(why), palette.error, cx)
                    .debug_selector(|| "memory-trouble".to_string())
            }))
    }
}

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .pt(px(8.))
        .text_role(TextRole::Label, cx)
        .text_color(hsla(cx.palette().text))
        .child(text)
}

pub(super) fn rows(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
}

fn nothing_yet(cx: &App) -> Div {
    let palette = cx.palette();
    rows(cx)
        .debug_selector(|| "no-memory-yet".to_string())
        .items_center()
        .gap(px(4.))
        .py(px(48.))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::NOTHING_YET),
        )
        .child(note(labels::FROM_YOUR_CHATS, palette.muted, cx))
        .child(note(labels::ELSEWHERE, palette.muted, cx))
}
