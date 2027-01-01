use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::Escape;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::learning_session::{MINUTES, Suggestion, WhySuggested};

use super::{
    CloseThePick, FIELD_CONTEXT, KEY_CONTEXT, Open, PickCard, PickFifth, PickFirst, PickFourth,
    PickSecond, PickThird, StartToLearn,
};
use crate::labels::learning_session as texts;
use crate::learning_session::row::{Ground, framed, trouble};
use crate::parts::button::{ButtonKind, NamedButton, button, text_button};
use crate::parts::numbered_choice::number_key;
use crate::parts::question_card::question_field;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FIELD_HEIGHT: f32 = 34.;
const ROW_HEIGHT: f32 = 50.;

impl Render for PickCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<PickCard>) -> impl IntoElement {
        let Some(open) = &self.open else {
            return div().into_any_element();
        };
        let is_in_the_field = self.field.focus_handle(cx).is_focused(window);
        let context = if is_in_the_field {
            FIELD_CONTEXT
        } else {
            KEY_CONTEXT
        };
        let field = question_field(&self.field, FIELD_HEIGHT, is_in_the_field, cx)
            .debug_selector(|| "name-a-topic".to_string());
        let rows = (!open.shown().is_empty()).then(|| self.rows(open, cx));
        let card = framed(Ground::Plain, cx)
            .debug_selector(|| "pick-a-topic".to_string())
            .key_context(context)
            .track_focus(&self.focus)
            .on_action(cx.listener(|card, _: &PickFirst, window, cx| card.pick(0, window, cx)))
            .on_action(cx.listener(|card, _: &PickSecond, window, cx| card.pick(1, window, cx)))
            .on_action(cx.listener(|card, _: &PickThird, window, cx| card.pick(2, window, cx)))
            .on_action(cx.listener(|card, _: &PickFourth, window, cx| card.pick(3, window, cx)))
            .on_action(cx.listener(|card, _: &PickFifth, window, cx| card.pick(4, window, cx)))
            .on_action(cx.listener(|card, _: &StartToLearn, _, cx| card.start(cx)))
            .on_action(cx.listener(|card, _: &CloseThePick, _, cx| card.close(cx)))
            .on_action(cx.listener(|card, _: &Escape, _, cx| card.close(cx)))
            .flex()
            .flex_col()
            .px(px(11.))
            .pt(px(11.))
            .pb(px(12.))
            .child(head(cx))
            .children(rows)
            .child(field)
            .children(trouble(open.trouble.as_ref(), cx))
            .child(self.foot(open, cx));
        let with_no_repo = (!open.has_a_repo).then(|| {
            div()
                .debug_selector(|| "with-no-repo".to_string())
                .text_role(TextRole::Body, cx)
                .text_color(hsla(cx.palette().muted))
                .child(texts::WITH_NO_REPO)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .w_full()
            .child(card)
            .children(with_no_repo)
            .into_any_element()
    }
}

fn head(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .px(px(4.))
        .pb(px(7.))
        .child(
            div()
                .text_role(TextRole::Heading, cx)
                .text_color(hsla(palette.text))
                .child(texts::WHAT_TO_LEARN),
        )
        .child(
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(texts::ONE_IDEA),
        )
}

impl PickCard {
    fn rows(&self, open: &Open, cx: &Context<PickCard>) -> Div {
        let (now, zone) = (Timestamp::now(), TimeZone::system());
        let rows = open.shown().iter().enumerate().map(|(place, row)| {
            let is_picked = open.picked == Some(place);
            self.row(place, row, is_picked, texts::why(row, now, &zone), cx)
        });
        div()
            .mb(px(12.))
            .p(px(3.))
            .rounded(px(9.))
            .border_1()
            .border_color(hsla(cx.palette().border))
            .children(rows)
    }

    fn row(
        &self,
        place: usize,
        row: &Suggestion,
        is_picked: bool,
        why: String,
        cx: &Context<PickCard>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let title = texts::title(row);
        let hover = hsla(palette.fill);
        let repo = row.topic.repo.as_ref();
        let badge = repo.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
        let text = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .children(badge)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_role(TextRole::Label, cx)
                            .text_color(hsla(palette.text))
                            .child(title.clone()),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(why),
            );
        let is_your_last_line = matches!(row.why, WhySuggested::StillUnclear { .. });
        div()
            .id(("topic", place))
            .button_named(title)
            .aria_selected(is_picked)
            .debug_selector(move || format!("topic-{}", place + 1))
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(ROW_HEIGHT))
            .pl(px(14.))
            .pr(px(6.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(is_picked, |row| row.bg(hsla(palette.ice)))
            .when(!is_picked, |row| row.hover(move |row| row.bg(hover)))
            .on_click(cx.listener(move |card, _, window, cx| card.pick(place, window, cx)))
            .child(number_key(place, is_picked, cx))
            .child(text)
            .children(is_your_last_line.then(|| self.dismiss_button(cx)))
    }

    fn dismiss_button(&self, cx: &Context<PickCard>) -> Stateful<Div> {
        let hover = hsla(cx.palette().text);
        text_button(div().id("dismiss-your-last-line"), texts::DISMISS, cx)
            .debug_selector(|| "dismiss-your-last-line".to_string())
            .flex_none()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .hover(move |style| style.text_color(hover))
            .child(texts::DISMISS)
            .on_click(cx.listener(|card, _, window, cx| {
                cx.stop_propagation();
                card.dismiss(window, cx)
            }))
    }

    fn foot(&self, open: &Open, cx: &Context<PickCard>) -> Div {
        let lengths = MINUTES.map(|minutes| {
            let is_taken = open.minutes == minutes;
            let kind = if is_taken {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            button(("minutes", minutes), texts::minutes(minutes), kind, cx)
                .debug_selector(move || format!("minutes-{minutes}"))
                .aria_selected(is_taken)
                .px(px(14.))
                .on_click(cx.listener(move |card, _, _, cx| card.take(minutes, cx)))
        });
        div()
            .mt(px(12.))
            .pl(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .mr(px(7.))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(texts::TIME),
            )
            .children(lengths)
            .child(div().flex_1())
            .child(self.start_button(open, cx))
    }

    fn start_button(&self, open: &Open, cx: &Context<PickCard>) -> AnyElement {
        let (label, kind) = if open.is_starting {
            (texts::STARTING, ButtonKind::Waiting)
        } else if self.what_to_learn(cx).is_some() {
            (texts::START, ButtonKind::Primary)
        } else {
            (texts::START, ButtonKind::Disabled)
        };
        button("start-to-learn", label, kind, cx)
            .debug_selector(|| "start-to-learn".to_string())
            .on_click(cx.listener(|card, _, _, cx| card.start(cx)))
            .into_any_element()
    }
}
