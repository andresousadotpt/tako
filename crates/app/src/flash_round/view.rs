use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    px,
};
use tako_protocol::practice::{
    Asks, ItemSource, PracticeAnswerResult, RatingDays, RightAnswer, SetAside, Verdict,
};
use tako_terminal::{visible, visible_lines};

use super::offer::Offer;
use super::{
    Answered, FlashRound, FlipOrGoOn, KEY_CONTEXT, Open, PickFirst, PickFourth, PickSecond,
    PickThird, Popover, Round, Step, Stop,
};
use crate::labels::flash_round as labels;
use crate::labels::practice;
use crate::parts::button::{ButtonKind, NamedButton, button, text_button};
use crate::parts::menu::opens_a_menu;
use crate::parts::numbered_choice::{Checked, Look, numbered_choice};
use crate::parts::question_card::{question_card, question_title, question_trouble};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::practice_page::popover::{READ_THIS_WIDTH, SOURCE_WIDTH, popover, read_this, source};
use crate::practice_page::rows::{code_box, error_box, rating_row};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const DOT_WIDTH: f32 = 14.;
const DOT_HEIGHT: f32 = 4.;
const LINE_HEIGHT: f32 = 28.;

impl Render for FlashRound {
    fn render(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) -> impl IntoElement {
        let shown = match (&self.round, &self.offer) {
            (Some(round), _) => Some(self.card(round, window, cx)),
            (None, Some(offer)) => Some(self.offer(offer, cx).into_any_element()),
            (None, None) => None,
        };
        div().children(shown.filter(|_| self.is_shown()))
    }
}

impl FlashRound {
    fn offer(&self, offer: &Offer, cx: &Context<FlashRound>) -> Div {
        let palette = cx.palette();
        let arms = self.at_work(&offer.session, cx);
        let text = arms.map(|arms| labels::offer(offer.items, arms));
        let not_now = button("flash-not-now", labels::NOT_NOW, ButtonKind::Secondary, cx)
            .debug_selector(|| "flash-not-now".to_string())
            .on_click(cx.listener(|round, _, window, cx| round.not_now(window, cx)));
        let start = button("flash-start", labels::START, ButtonKind::Primary, cx)
            .debug_selector(|| "flash-start".to_string())
            .track_focus(&self.start)
            .on_click(cx.listener(|round, _, window, cx| round.starts(window, cx)));
        question_card(cx)
            .debug_selector(|| "flash-offer".to_string())
            .flex_row()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .child("✦"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .children(text),
            )
            .child(not_now)
            .child(start)
    }

    fn card(&self, round: &Round, window: &Window, cx: &Context<FlashRound>) -> AnyElement {
        let card = question_card(cx)
            .id("flash-round")
            .debug_selector(|| "flash-round".to_string())
            .relative()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|card, _: &PickFirst, window, cx| card.pick(0, window, cx)))
            .on_action(cx.listener(|card, _: &PickSecond, window, cx| card.pick(1, window, cx)))
            .on_action(cx.listener(|card, _: &PickThird, window, cx| card.pick(2, window, cx)))
            .on_action(cx.listener(|card, _: &PickFourth, window, cx| card.pick(3, window, cx)))
            .on_action(
                cx.listener(|card, _: &FlipOrGoOn, window, cx| card.flips_or_goes_on(window, cx)),
            )
            .on_action(cx.listener(|card, _: &Stop, window, cx| card.stop(window, cx)));
        match &round.step {
            Step::Aside(to) => card.child(self.aside(*to, round, cx)).into_any_element(),
            Step::Open(open) => card
                .child(self.head(round, cx))
                .children(question(round, trouble(open, cx), cx))
                .child(self.answers(round, open, cx))
                .children((!open.is_flipped).then(|| self.footer(round, None, cx)))
                .into_any_element(),
            Step::Answered(answered) => card
                .on_hover(cx.listener(|card, is_over: &bool, _, cx| {
                    if *is_over {
                        card.stays(cx);
                    }
                }))
                .child(self.head(round, cx))
                .children(question(round, None, cx))
                .child(checked(round, answered, cx))
                .children(right_answer_in_one_line(&answered.result, cx))
                .child(self.footer(round, Some(self.next(round, answered, window, cx)), cx))
                .into_any_element(),
        }
    }

    fn head(&self, round: &Round, cx: &Context<FlashRound>) -> Div {
        let palette = cx.palette();
        let dot = |at: usize| {
            let color = if at < round.place {
                palette.tako_blue
            } else {
                palette.ice_strong
            };
            div()
                .w(px(DOT_WIDTH))
                .h(px(DOT_HEIGHT))
                .rounded(px(DOT_HEIGHT / 2.))
                .bg(hsla(color))
        };
        let small = || {
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
        };
        let ends = if round.arms_are_done {
            labels::CLOSE
        } else {
            labels::STOP
        };
        let stop = text_button(div().id("flash-stop"), ends, cx)
            .debug_selector(|| "flash-stop".to_string())
            .flex()
            .gap(px(7.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(labels::ESC)
            .child(ends)
            .on_click(cx.listener(|card, _, window, cx| card.stop(window, cx)));
        div()
            .flex()
            .items_center()
            .child(question_title(labels::TITLE, cx))
            .child(
                div()
                    .ml(px(14.))
                    .mr(px(8.))
                    .flex()
                    .gap(px(4.))
                    .children((0..round.total).map(dot)),
            )
            .child(
                small()
                    .flex_1()
                    .child(labels::place(round.place, round.total)),
            )
            .child(stop)
    }

    fn answers(&self, round: &Round, open: &Open, cx: &Context<FlashRound>) -> Div {
        match &round.item.asks {
            Asks::Choice { choices } => {
                rows().children(choices.iter().enumerate().map(|(place, text)| {
                    let text = visible(text);
                    numbered_choice(place, text.clone(), Look::default(), cx)
                        .id(("flash-choice", place))
                        .button_named(text)
                        .debug_selector(move || format!("flash-choice-{}", place + 1))
                        .cursor_pointer()
                        .on_click(self.picks(place, cx))
                }))
            }
            Asks::Rating { back, days } if open.is_flipped => div()
                .mt(px(4.))
                .child(text(visible_lines(back), cx).debug_selector(|| "flash-back".to_string()))
                .child(self.ratings(days, cx)),
            Asks::Rating { .. } => {
                let flip = text_button(div().id("flash-flip"), practice::SPACE_TO_FLIP, cx)
                    .debug_selector(|| "flash-flip".to_string())
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(practice::SPACE_TO_FLIP)
                    .on_click(cx.listener(|card, _, window, cx| {
                        card.flips_or_goes_on(window, cx);
                    }));
                div().mt(px(6.)).flex().child(flip)
            }
            Asks::Words | Asks::Order { .. } | Asks::Gap { .. } | Asks::Drill { .. } => div(),
        }
    }

    fn picks(
        &self,
        place: usize,
        cx: &Context<FlashRound>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |card, _: &ClickEvent, window, cx| card.pick(place, window, cx))
    }

    fn ratings(&self, days: &RatingDays, cx: &Context<FlashRound>) -> Div {
        let today = super::today();
        let ratings = [
            (practice::FORGOT, &days.forgot),
            (practice::WITH_EFFORT, &days.with_effort),
            (practice::EASILY, &days.easily),
        ];
        let rows = ratings.into_iter().enumerate().map(|(place, (name, day))| {
            rating_row(place, name, practice::in_days(day, today), cx)
                .flex_auto()
                .whitespace_nowrap()
                .on_click(self.picks(place, cx))
        });
        div()
            .mt(px(8.))
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(rows)
    }

    fn next(
        &self,
        round: &Round,
        answered: &Answered,
        window: &Window,
        cx: &Context<FlashRound>,
    ) -> Stateful<Div> {
        let is_right = answered.result.verdict == Verdict::Right;
        let kind = if is_right {
            ButtonKind::Secondary
        } else {
            ButtonKind::Primary
        };
        let read_out = match (is_right, right_choice(round, &answered.result)) {
            (true, _) => labels::RIGHT_THEN_NEXT.to_string(),
            (false, Some((_, right))) => labels::wrong_then_next(&right),
            (false, None) => labels::NEXT.to_string(),
        };
        self.next_button(kind, cx)
            .when(window.is_a11y_active(), |next| next.aria_label(read_out))
    }

    fn next_button(&self, kind: ButtonKind, cx: &Context<FlashRound>) -> Stateful<Div> {
        button("flash-next", labels::NEXT, kind, cx)
            .debug_selector(|| "flash-next".to_string())
            .track_focus(&self.next)
            .on_click(cx.listener(|card, _, window, cx| card.goes_on(window, cx)))
    }

    fn aside(&self, to: SetAside, round: &Round, cx: &Context<FlashRound>) -> Div {
        let is_flagged = to == SetAside::Flagged;
        let says = if is_flagged {
            practice::IS_FLAGGED
        } else {
            practice::WAITS_FOR_A_LEARNING_SESSION
        };
        let has_changed = round.item.has_changed;
        let undo = button("flash-undo", practice::UNDO, ButtonKind::Secondary, cx)
            .debug_selector(|| "flash-undo".to_string())
            .on_click(cx.listener(move |card, _, _, cx| {
                card.set_aside(SetAside::Back { has_changed }, cx);
            }));
        div()
            .debug_selector(|| "flash-aside".to_string())
            .flex()
            .items_center()
            .gap(px(8.))
            .child(text(says.to_string(), cx).flex_1().min_w_0())
            .child(undo)
            .child(self.next_button(ButtonKind::Primary, cx))
    }

    fn footer(&self, round: &Round, next: Option<Stateful<Div>>, cx: &Context<FlashRound>) -> Div {
        let palette = cx.palette();
        let item = &round.item;
        let badge = item.item.repo.as_ref();
        let badge = badge.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
        let has_a_source = !matches!(item.source, ItemSource::Command { .. });
        let name = match &item.source {
            ItemSource::Lines { path, .. } => practice::short_path(&visible(path)),
            ItemSource::Page { url } => practice::address(&visible(url)),
            ItemSource::Command { command } => visible(command),
        };
        let shown = div().min_w_0().truncate().child(name.clone());
        let source = if next.is_some() && has_a_source {
            self.opens_the_source(round, name.into(), cx)
                .child(shown)
                .into_any_element()
        } else {
            shown.into_any_element()
        };
        let actions = next.is_none().then(|| {
            let skip = small_action("flash-skip", labels::SKIP, cx)
                .on_click(cx.listener(|card, _, window, cx| card.skip(window, cx)));
            let too_hard = small_action("flash-too-hard", practice::TOO_HARD, cx)
                .on_click(cx.listener(|card, _, _, cx| card.set_aside(SetAside::TooHard, cx)));
            let flag = small_action("flash-flag", practice::FLAG, cx)
                .on_click(cx.listener(|card, _, _, cx| card.set_aside(SetAside::Flagged, cx)));
            div()
                .flex()
                .flex_none()
                .gap(px(14.))
                .children([skip, too_hard, flag])
        });
        div()
            .mt(px(10.))
            .relative()
            .flex()
            .items_center()
            .min_h(px(LINE_HEIGHT))
            .gap(px(6.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .children(badge)
            .child(div().flex().flex_1().min_w_0().child(source))
            .children(actions)
            .children(next)
            .children(self.popover(round, cx))
    }

    fn opens_the_source(
        &self,
        round: &Round,
        name: SharedString,
        cx: &Context<FlashRound>,
    ) -> Stateful<Div> {
        opens_a_menu(
            text_button(div().id("flash-source"), name, cx)
                .debug_selector(|| "flash-source".to_string())
                .min_w_0(),
            round.popover.is_some(),
            cx.listener(|card, _, _, cx| card.show_the_source(cx)),
            cx.listener(|card, _, _, cx| card.close_the_popover(cx)),
        )
    }

    fn popover(&self, round: &Round, cx: &Context<FlashRound>) -> Option<Div> {
        let (width, content) = match round.popover? {
            Popover::ReadThis => (READ_THIS_WIDTH, read_this(&round.item.read_this, cx)),
            Popover::Source => {
                let text = round.source.as_ref()?.as_deref();
                (SOURCE_WIDTH, source(&round.item, text, cx)?)
            }
        };
        let closes = cx.listener(|card, _, _, cx| card.close_the_popover(cx));
        Some(popover(width, content, closes, cx))
    }
}

fn rows() -> Div {
    div().mt(px(6.)).flex().flex_col()
}

fn text(says: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().text))
        .child(says)
}

fn small_action(id: &'static str, name: &'static str, cx: &App) -> Stateful<Div> {
    let hover = hsla(cx.palette().text);
    text_button(div().id(id), name, cx)
        .debug_selector(move || id.to_string())
        .hover(move |style| style.text_color(hover))
        .child(name)
}

fn question(round: &Round, trouble: Option<Div>, cx: &App) -> Vec<Div> {
    let palette = cx.palette();
    let item = &round.item;
    let title = div()
        .mt(px(4.))
        .text_role(TextRole::Heading, cx)
        .text_color(hsla(palette.text))
        .child(visible(&item.question));
    let is_the_last = round.arms_are_done.then(|| {
        div()
            .debug_selector(|| "flash-arms-are-done".to_string())
            .mt(px(4.))
            .text_role(TextRole::Detail, cx)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hsla(palette.tako_blue_text))
            .child(labels::THE_ARMS_ARE_DONE)
    });
    let framed = |block: Div| {
        block
            .mt(px(8.))
            .border_1()
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.background))
    };
    let code = item.code.as_deref().map(|code| {
        framed(code_box(&visible_lines(code), cx)).debug_selector(|| "flash-code".to_string())
    });
    let error = item
        .error
        .as_deref()
        .map(|error| framed(error_box(error, cx)));
    [Some(title), is_the_last, trouble, code, error]
        .into_iter()
        .flatten()
        .collect()
}

fn trouble(open: &Open, cx: &App) -> Option<Div> {
    let says = open.trouble.clone()?;
    let again = div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::PICK_IT_AGAIN);
    let trouble = question_trouble(says, cx).debug_selector(|| "flash-trouble".to_string());
    Some(div().child(trouble).child(again))
}

fn right_choice(round: &Round, result: &PracticeAnswerResult) -> Option<(usize, String)> {
    let Asks::Choice { choices } = &round.item.asks else {
        return None;
    };
    let Some(RightAnswer::Choice { choice }) = result.right else {
        return None;
    };
    Some((choice, visible(choices.get(choice)?)))
}

fn checked(round: &Round, answered: &Answered, cx: &App) -> Div {
    let Asks::Choice { choices } = &round.item.asks else {
        return div();
    };
    let is_right = answered.result.verdict == Verdict::Right;
    let right = right_choice(round, &answered.result).map(|(choice, _)| choice);
    let look = |place: usize| {
        let is_yours = answered.choice == Some(place);
        let checked = match (is_yours, is_right) {
            (true, true) => Some(Checked::Right),
            (true, false) => Some(Checked::Wrong),
            (false, _) => (right == Some(place)).then_some(Checked::Right),
        };
        Look {
            checked,
            ..Look::default()
        }
    };
    rows().children(choices.iter().enumerate().map(|(place, text)| {
        numbered_choice(place, visible(text), look(place), cx)
            .debug_selector(move || format!("flash-choice-{}", place + 1))
    }))
}

fn right_answer_in_one_line(result: &PracticeAnswerResult, cx: &App) -> Option<Div> {
    let is_wrong = result.verdict != Verdict::Right;
    let first = visible_lines(&result.answer);
    let first = first.lines().find(|line| !line.trim().is_empty())?;
    is_wrong.then(|| {
        text(first.to_string(), cx)
            .debug_selector(|| "flash-answer".to_string())
            .mt(px(8.))
            .truncate()
    })
}
