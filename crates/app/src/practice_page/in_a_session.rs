use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::practice::{
    Asks, ItemSource, PracticeAnswerResult, PracticeItem, PracticeReply, SetAside, Verdict,
};
use tako_terminal::visible;

use super::card::{done_body, trouble};
use super::rows::{checked_choices, shown_on_ice, text_under};
use super::{Answered, Card, Popover, PracticePage, Stage};
use crate::connection::Connection;
use crate::labels::practice as labels;
use crate::parts::button::NamedButton;
use crate::parts::numbered_choice::{Look, numbered_choice};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub enum Stands<'a> {
    Open,
    Answered(&'a PracticeAnswerResult),
    Aside(SetAside),
}

impl PracticePage {
    pub fn with_only(
        item: PracticeItem,
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) -> PracticePage {
        let card = Card::new(item, window, cx);
        PracticePage::with(vec![card], connection, window, Vec::new())
    }

    pub fn how_the_only_one_stands(&self) -> Option<Stands<'_>> {
        Some(match &self.cards.first()?.stage {
            Stage::Open(_) => Stands::Open,
            Stage::Done(answered) => Stands::Answered(&answered.result),
            Stage::Aside(to) => Stands::Aside(*to),
        })
    }

    pub fn set_the_only_one_aside(&mut self, to: SetAside, cx: &mut Context<PracticePage>) {
        if let Some(card) = self.cards.first() {
            let item = card.item.item.clone();
            self.set_aside(&item, to, cx);
        }
    }

    pub fn the_only_one(&self, window: &Window, cx: &Context<PracticePage>) -> Option<AnyElement> {
        let card = self.cards.first()?;
        let item = &card.item;
        let body = match &card.stage {
            Stage::Open(open) => match (&open.compared, &item.asks) {
                (Some(compared), _) => self.compare_it_yourself(item, compared, cx),
                (None, Asks::Choice { choices }) => vec![numbered(item, choices, cx)],
                (None, _) => self.answers(card, open, window, cx),
            },
            Stage::Done(answered) => answered_body(item, answered, cx),
            Stage::Aside(_) => Vec::new(),
        };
        let shows_the_code = matches!(
            (&card.stage, &item.asks),
            (Stage::Open(_), _) | (Stage::Done(_), Asks::Choice { .. })
        );
        let above = shows_the_code.then(|| shown_on_ice(item, cx));
        let question = div()
            .mt(px(4.))
            .text_role(TextRole::Heading, cx)
            .text_color(hsla(cx.palette().text))
            .child(visible(&item.question));
        Some(
            self.that_takes_keys(card, window, cx)
                .flex()
                .flex_col()
                .child(question)
                .children(above.into_iter().flatten())
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(body),
                )
                .children(trouble(card, cx))
                .into_any_element(),
        )
    }

    pub fn where_the_only_one_is_from(&self, cx: &Context<PracticePage>) -> Option<Div> {
        let card = self.cards.first()?;
        let item = &card.item;
        let badge = item.item.repo.as_ref();
        let badge = badge.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
        let name = match &item.source {
            ItemSource::Lines { path, .. } => labels::short_path(&visible(path)),
            ItemSource::Page { url } => labels::address(&visible(url)),
            ItemSource::Command { command } => visible(command),
        };
        let shown = div().min_w_0().truncate().child(name.clone());
        let gives_it_away = !matches!(card.stage, Stage::Done(_));
        let source = if gives_it_away || matches!(item.source, ItemSource::Command { .. }) {
            shown.into_any_element()
        } else {
            self.opens(card, ("practice-source", name), Popover::Source, cx)
                .min_w_0()
                .child(shown)
                .into_any_element()
        };
        Some(
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(6.))
                .children(badge)
                .child(source)
                .children(self.popover(card, cx)),
        )
    }
}

fn numbered(item: &PracticeItem, choices: &[String], cx: &Context<PracticePage>) -> AnyElement {
    let rows = choices.iter().enumerate().map(|(place, text)| {
        let (item, text) = (item.item.clone(), visible(text));
        numbered_choice(place, text.clone(), Look::default(), cx)
            .id(("practice-choice", place))
            .button_named(text)
            .debug_selector(move || format!("practice-choice-{}", place + 1))
            .cursor_pointer()
            .on_click(cx.listener(move |page, _, window, cx| page.pick(&item, place, window, cx)))
    });
    div().flex().flex_col().children(rows).into_any_element()
}

fn answered_body(
    item: &PracticeItem,
    answered: &Answered,
    cx: &Context<PracticePage>,
) -> Vec<AnyElement> {
    let (PracticeReply::Choice { choice }, Asks::Choice { choices }) =
        (&answered.reply, &item.asks)
    else {
        return done_body(item, answered, cx);
    };
    let result = &answered.result;
    let rows = checked_choices(choices, Some(*choice), result, cx);
    let rows = div().flex().flex_col().children(rows);
    let why = (result.verdict != Verdict::Right)
        .then(|| text_under(&result.answer, cx).into_any_element());
    std::iter::once(rows.into_any_element())
        .chain(why)
        .collect()
}
