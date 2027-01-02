use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use tako_protocol::bot::{KnownFact, WaitingChange, WaitingFact};
use tako_terminal::visible;

use super::{About, Writing, labels};
use crate::bots_page::BotsPage;
use crate::bots_page::labels::name;
use crate::bots_page::list::face_of;
use crate::parts::button::{ButtonKind, button};
use crate::parts::face::face;
use crate::parts::field::{labeled, one_line, several_lines};
use crate::pull_requests::draw::{buttons, note};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FACE: f32 = 20.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whose {
    OneBot,
    AllBots,
}

impl BotsPage {
    pub(super) fn waiting_card(
        &self,
        place: usize,
        fact: &WaitingFact,
        whose: Whose,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        let palette = cx.palette();
        let about = About::Waiting(fact.bot.clone(), fact.name.clone());
        let border = if fact.reads_like_an_order {
            palette.error_border
        } else {
            palette.border
        };
        let trouble = self.memory.trouble_with(&about);
        let card = div()
            .debug_selector(move || format!("waiting-{place}"))
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(15.))
            .py(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(palette.background))
            .child(self.whose_fact(fact, whose, cx));
        let card = match self.memory.writes(&about) {
            Some(writing) => card.child(self.your_words(fact, writing, window, cx)),
            None => card
                .child(what_it_says(&fact.description, &fact.text, cx))
                .children(what_it_knows_now(fact, cx))
                .when(fact.reads_like_an_order, |card| card.child(an_order(cx)))
                .child(self.answers(place, fact, cx)),
        };
        card.children(trouble.map(|why| {
            note(visible(why), palette.error, cx).debug_selector(|| "memory-trouble".to_string())
        }))
    }

    fn whose_fact(&self, fact: &WaitingFact, whose: Whose, cx: &App) -> Div {
        let palette = cx.palette();
        let what = note(labels::what_changes(fact), palette.muted, cx);
        if whose == Whose::OneBot {
            return what;
        }
        let mut bots = self.list.iter().flat_map(|list| &list.bots);
        let bot = bots.find(|bot| bot.id == fact.bot);
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(bot.map(|bot| face(&bot.id, face_of(bot), FACE, cx)))
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(name(&fact.bot)),
            )
            .child(what.min_w_0().truncate())
    }

    fn answers(&self, place: usize, fact: &WaitingFact, cx: &Context<BotsPage>) -> Div {
        let answer = |id: &'static str, label: &'static str, kind| {
            button((id, place), label, kind, cx).debug_selector(move || format!("{id}-{place}"))
        };
        let (kept, dropped, edited) = (fact.clone(), fact.clone(), fact.clone());
        let keep = cx.listener(move |page, _, _, cx| page.keep(&kept, cx));
        let drop = cx.listener(move |page, _, _, cx| page.drop_it(&dropped, cx));
        let (main, other) = (ButtonKind::Primary, ButtonKind::Secondary);
        match &fact.change {
            WaitingChange::Remove(_) => buttons()
                .child(answer("keep", labels::FORGET_IT, main).on_click(keep))
                .child(answer("drop", labels::KEEP_IT, other).on_click(drop)),
            WaitingChange::Add | WaitingChange::Replace(_) if fact.reads_like_an_order => buttons()
                .child(answer("drop", labels::DROP, main).on_click(drop))
                .child(answer("keep", labels::KEEP_ANYWAY, other).on_click(keep)),
            WaitingChange::Add | WaitingChange::Replace(_) => {
                let edit = cx.listener(move |page, _, window, cx| {
                    let about = About::Waiting(edited.bot.clone(), edited.name.clone());
                    let words = (edited.description.clone(), edited.text.clone());
                    page.write(about, words, window, cx);
                });
                buttons()
                    .child(answer("keep", labels::KEEP, main).on_click(keep))
                    .child(answer("drop", labels::DROP, other).on_click(drop))
                    .child(answer("edit", labels::EDIT, other).on_click(edit))
            }
        }
    }

    fn your_words(
        &self,
        fact: &WaitingFact,
        writing: &Writing,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        let fact = fact.clone();
        let (main, other) = (ButtonKind::Primary, ButtonKind::Secondary);
        let keep = button("keep-your-words", labels::KEEP_YOUR_WORDS, main, cx)
            .debug_selector(|| "keep-your-words".to_string())
            .on_click(cx.listener(move |page, _, _, cx| page.keep(&fact, cx)));
        let cancel = button("stop-writing", labels::CANCEL, other, cx)
            .debug_selector(|| "stop-writing".to_string())
            .on_click(cx.listener(|page, _, _, cx| page.stop_writing(cx)));
        let about = one_line(
            "about-the-fact",
            &writing.description,
            TextRole::Body,
            window,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(labeled(labels::ABOUT, about, cx))
            .child(labeled(
                labels::WHOLE_FACT,
                several_lines("the-whole-fact", &writing.text, window, cx),
                cx,
            ))
            .child(buttons().child(keep).child(cancel))
    }
}

fn what_it_says(description: &str, text: &str, cx: &App) -> Div {
    let palette = cx.palette();
    let rest = Some(text.trim()).filter(|text| !text.is_empty() && *text != description.trim());
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_role(TextRole::Message, cx)
                .text_color(hsla(palette.text))
                .child(labels::quoted(description)),
        )
        .children(rest.map(|rest| note(visible(rest), palette.muted, cx)))
}

fn what_it_knows_now(fact: &WaitingFact, cx: &App) -> Option<Div> {
    let WaitingChange::Replace(KnownFact {
        description, text, ..
    }) = &fact.change
    else {
        return None;
    };
    let palette = cx.palette();
    let now = div()
        .flex()
        .gap(px(12.))
        .px(px(10.))
        .py(px(7.))
        .rounded(px(6.))
        .bg(hsla(palette.fill))
        .child(
            note(labels::NOW, palette.muted, cx)
                .flex_none()
                .text_role(TextRole::Button, cx),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(3.))
                .child(note(labels::quoted(description), palette.muted, cx))
                .children(
                    (text.trim() != description.trim() && !text.trim().is_empty())
                        .then(|| note(visible(text.trim()), palette.muted, cx)),
                ),
        );
    Some(now)
}

fn an_order(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "reads-like-an-order".to_string())
        .px(px(10.))
        .py(px(6.))
        .rounded(px(6.))
        .bg(hsla(palette.error_box))
        .child(note(labels::AN_ORDER, palette.error, cx))
}
