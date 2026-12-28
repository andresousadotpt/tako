use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, Focusable, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    px,
};
use gpui_component::input::{Escape, Input};
use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState, GuessedFile};
use tako_protocol::task::Confidence;

use super::{
    Asked, DontKnow, FIELD_CONTEXT, GuessCard, KEY_CONTEXT, Peek, PickFirst, PickFourth,
    PickSecond, PickThird,
};
use crate::labels::guess as labels;
use crate::parts::button::text_button;
use crate::parts::check_box::{CheckBoxState, check_box};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use tako_protocol::guess::GuessReply;
use tako_terminal::visible;

const CORNERS: f32 = 13.;
const SHORT_TIME: u32 = 5;
const WRITER: &str = "Writer";
const LEVELS: [(Confidence, &str); 3] = [
    (Confidence::Guessing, "sure-guessing"),
    (Confidence::FairlySure, "sure-fairly"),
    (Confidence::Certain, "sure-certain"),
];

impl Render for GuessCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<GuessCard>) -> impl IntoElement {
        self.was_drawn = true;
        let guess = self.guess(cx).cloned();
        let shown = guess.map(|guess| match (&guess.state, &self.asked) {
            (GuessState::Open, Some(asked)) => self.question(&guess, asked, window, cx),
            (GuessState::Guessed { answer, confidence }, _) => {
                self.your_guess(&guess, answer, *confidence, cx)
            }
            (GuessState::Gap, _) => self.no_guess(cx),
            _ => div().into_any_element(),
        });
        div().children(shown)
    }
}

impl GuessCard {
    fn question(
        &self,
        guess: &Guess,
        asked: &Asked,
        window: &Window,
        cx: &Context<GuessCard>,
    ) -> AnyElement {
        let palette = cx.palette();
        let is_in_the_field = asked.field.focus_handle(cx).is_focused(window);
        let context = if is_in_the_field {
            FIELD_CONTEXT
        } else {
            KEY_CONTEXT
        };
        let answers = match &guess.answer_with {
            AnswerWith::Words => self.in_words(asked, is_in_the_field, cx),
            AnswerWith::Choice { choices } => self.choices(choices, asked, is_in_the_field, cx),
            AnswerWith::Files => self.files(asked, is_in_the_field, cx),
        };
        let trouble = asked.trouble.clone().map(|text| {
            div()
                .debug_selector(|| "guess-not-sent".to_string())
                .mt(px(6.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.error))
                .child(text)
        });
        card(cx)
            .debug_selector(|| "guess-card".to_string())
            .key_context(context)
            .track_focus(&self.focus)
            .on_action(cx.listener(|card, _: &PickFirst, window, cx| card.pick(0, window, cx)))
            .on_action(cx.listener(|card, _: &PickSecond, window, cx| card.pick(1, window, cx)))
            .on_action(cx.listener(|card, _: &PickThird, window, cx| card.pick(2, window, cx)))
            .on_action(cx.listener(|card, _: &PickFourth, window, cx| card.pick(3, window, cx)))
            .on_action(cx.listener(|card, _: &Peek, _, cx| card.peek(cx)))
            .on_action(cx.listener(|card, _: &DontKnow, _, cx| card.dont_know(cx)))
            .on_action(cx.listener(|card, _: &Escape, _, cx| card.dont_know(cx)))
            .child(self.head(asked, cx))
            .child(
                div()
                    .mt(px(4.))
                    .text_role(TextRole::Heading, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&guess.question)),
            )
            .child(answers)
            .children(trouble)
            .into_any_element()
    }

    fn dont_know(&mut self, cx: &mut Context<GuessCard>) {
        self.reply(GuessReply::DontKnow, cx);
    }

    fn head(&self, asked: &Asked, cx: &Context<GuessCard>) -> Div {
        let palette = cx.palette();
        let left = asked.seconds_left;
        let (time_color, weight) = if left <= SHORT_TIME {
            (palette.soon, FontWeight::SEMIBOLD)
        } else {
            (palette.muted, FontWeight::NORMAL)
        };
        let dont_know = text_button(div().id("dont-know"), cx)
            .debug_selector(|| "dont-know".to_string())
            .flex()
            .gap(px(7.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(labels::ESC)
            .child(labels::DONT_KNOW)
            .on_click(cx.listener(|card, _, _, cx| card.dont_know(cx)));
        div()
            .flex()
            .items_center()
            .child(title(labels::QUICK_GUESS, cx).flex_1())
            .child(
                div()
                    .debug_selector(|| "guess-time-left".to_string())
                    .mr(px(63.))
                    .text_role(TextRole::Small, cx)
                    .font_weight(weight)
                    .text_color(hsla(time_color))
                    .child(labels::time_left(left)),
            )
            .child(dont_know)
    }

    fn in_words(&self, asked: &Asked, is_focused: bool, cx: &Context<GuessCard>) -> Div {
        div()
            .child(field(asked, 38., is_focused, cx).mt(px(8.)))
            .child(self.how_sure(labels::HOW_SURE.to_string(), cx))
    }

    fn choices(
        &self,
        choices: &[String],
        asked: &Asked,
        is_focused: bool,
        cx: &Context<GuessCard>,
    ) -> Div {
        let something_else = choices.len();
        let texts = choices.iter().map(|text| visible(text));
        let rows = texts
            .chain([labels::SOMETHING_ELSE.to_string()])
            .enumerate()
            .map(|(place, text)| {
                let is_picked = asked.choice == Some(place);
                self.choice(place, text, place == something_else, is_picked, cx)
            });
        let writes = asked.choice == Some(something_else);
        div()
            .mt(px(6.))
            .flex()
            .flex_col()
            .children(rows)
            .children(writes.then(|| field(asked, 38., is_focused, cx).mt(px(4.))))
    }

    fn choice(
        &self,
        place: usize,
        text: String,
        is_something_else: bool,
        is_picked: bool,
        cx: &Context<GuessCard>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let color = if is_something_else {
            palette.muted
        } else {
            palette.text
        };
        let key = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(20.))
            .rounded(px(5.))
            .border_1()
            .border_color(hsla(palette.border_strong))
            .bg(hsla(palette.background))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.text_soft))
            .when(is_picked, |key| {
                key.bg(hsla(palette.tako_blue))
                    .border_color(hsla(palette.tako_blue))
                    .text_color(hsla(palette.on_tako_blue))
            })
            .child((place + 1).to_string());
        div()
            .id(("guess-choice", place))
            .debug_selector(move || format!("guess-choice-{}", place + 1))
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(36.))
            .mx(px(-8.))
            .px(px(7.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.ice))
            .cursor_pointer()
            .when(is_picked, |row| {
                row.border_color(hsla(palette.ice_strong))
                    .bg(hsla(palette.background))
            })
            .on_click(cx.listener(move |card, _, window, cx| card.pick(place, window, cx)))
            .child(key)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(color))
                    .child(text),
            )
            .children(is_picked.then(|| self.levels(cx)))
    }

    fn files(&self, asked: &Asked, is_focused: bool, cx: &Context<GuessCard>) -> Div {
        let listed = asked.listed_files();
        let nothing = listed.is_empty() && asked.search.is_some();
        let rows = listed
            .into_iter()
            .enumerate()
            .map(|(place, (file, is_picked))| self.file(place, file, is_picked, cx));
        let nothing = nothing.then(|| {
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(labels::NO_FILE_MATCHES)
        });
        div()
            .child(field(asked, 32., is_focused, cx).mt(px(8.)))
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .flex_col()
                    .children(rows)
                    .children(nothing),
            )
            .child(self.how_sure(labels::how_sure(asked.files.len()), cx))
    }

    fn file(
        &self,
        place: usize,
        file: GuessedFile,
        is_picked: bool,
        cx: &Context<GuessCard>,
    ) -> Stateful<Div> {
        let state = if is_picked {
            CheckBoxState::On
        } else {
            CheckBoxState::Off
        };
        let path = visible(&file.path);
        let badge = badge_unless_scratch(&file.repo.0, BadgeSize::Small, cx);
        div()
            .id(("guess-file", place))
            .debug_selector(move || format!("guess-file-{}", place + 1))
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(27.))
            .px(px(4.))
            .cursor_pointer()
            .on_click(cx.listener(move |card, _, _, cx| card.pick_or_drop(&file, cx)))
            .child(check_box(("guess-file-check", place), state, cx))
            .children(badge)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(path),
            )
    }

    fn how_sure(&self, text: String, cx: &Context<GuessCard>) -> Div {
        div()
            .mt(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(text),
            )
            .child(self.levels(cx))
    }

    fn levels(&self, cx: &Context<GuessCard>) -> Div {
        let palette = cx.palette();
        let can_send = self.answer(cx).is_some();
        let color = if can_send {
            palette.text_soft
        } else {
            palette.muted
        };
        let level = |(confidence, id): (Confidence, &'static str)| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .px(px(12.))
                .py(px(3.))
                .rounded(px(5.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(color))
                .when(can_send, |level| {
                    level
                        .tab_index(0)
                        .cursor_pointer()
                        .hover(|style| style.bg(hsla(palette.fill)))
                        .focus_visible(|style| style.bg(hsla(palette.fill)))
                        .on_click(cx.listener(move |card, _, _, cx| {
                            cx.stop_propagation();
                            card.say_how_sure(confidence, cx);
                        }))
                })
                .child(labels::sure(confidence))
        };
        div()
            .flex()
            .flex_none()
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border_strong))
            .bg(hsla(palette.background))
            .children(LEVELS.map(level))
    }

    fn your_guess(
        &self,
        guess: &Guess,
        answer: &GuessAnswer,
        confidence: Confidence,
        cx: &App,
    ) -> AnyElement {
        let palette = cx.palette();
        let row = div()
            .mt(px(4.))
            .flex()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(in_one_line(guess, answer)),
            )
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::sure(confidence)),
            );
        let later =
            labels::next_to_the_result(&self.found_by(cx).unwrap_or_else(|| self.who_writes(cx)));
        card(cx)
            .debug_selector(|| "your-guess".to_string())
            .child(title(labels::YOUR_GUESS, cx))
            .child(row)
            .child(
                div()
                    .mt(px(4.))
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(later),
            )
            .into_any_element()
    }

    fn no_guess(&self, cx: &App) -> AnyElement {
        let text = match self.found_by(cx) {
            Some(finder) => labels::thats_fine_until(&finder),
            None => labels::thats_fine(&self.who_writes(cx)),
        };
        card(cx)
            .debug_selector(|| "no-guess".to_string())
            .child(title(labels::NO_GUESS, cx))
            .child(
                div()
                    .mt(px(4.))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(text),
            )
            .into_any_element()
    }

    fn found_by(&self, cx: &App) -> Option<String> {
        let guess = self.task(cx)?.guess.as_ref()?;
        guess.found_by.as_deref().map(visible)
    }

    fn who_writes(&self, cx: &App) -> String {
        let plan = self.task(cx).and_then(|task| task.plan.as_ref());
        let writer = plan.and_then(|plan| {
            let mut arms = plan.arms.iter().filter(|arm| arm.off.is_none());
            arms.find(|arm| arm.stage == "Write")
        });
        writer.map_or_else(|| WRITER.to_string(), |arm| visible(&arm.name))
    }
}

fn in_one_line(guess: &Guess, answer: &GuessAnswer) -> SharedString {
    let text = match (answer, &guess.answer_with) {
        (GuessAnswer::Words { text }, _) => text.clone(),
        (GuessAnswer::Choice { choice }, AnswerWith::Choice { choices }) => {
            choices.get(*choice).cloned().unwrap_or_default()
        }
        (GuessAnswer::Choice { .. }, _) => String::new(),
        (GuessAnswer::Files { files }, _) => {
            let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
            paths.join(", ")
        }
    };
    visible(&text).into()
}

fn title(text: &'static str, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(text)
}

fn card(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(12.))
        .rounded_t(px(CORNERS))
        .border_b_1()
        .border_color(hsla(palette.ice_strong))
        .bg(hsla(palette.ice))
}

fn field(asked: &Asked, height: f32, is_focused: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let border = if is_focused {
        palette.active
    } else {
        palette.border_strong
    };
    div()
        .debug_selector(|| "guess-field".to_string())
        .flex()
        .items_center()
        .h(px(height))
        .px(px(11.))
        .rounded(px(7.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(palette.background))
        .child(
            Input::new(&asked.field)
                .appearance(false)
                .p_0()
                .text_role(TextRole::Body, cx),
        )
}
