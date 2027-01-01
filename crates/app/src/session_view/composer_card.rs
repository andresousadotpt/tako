use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    Styled, Window, div, px,
};
use gpui_component::Size;
use gpui_component::input::Textarea;

use super::{SessionView, Target};
use crate::composer;
use crate::labels::Composer;
use crate::model_picker::{self, ModelPicks, Picker};
use crate::new_session::layout;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const NOTES_MOVE_UP: Pixels = px(6.);

impl SessionView {
    pub(super) fn composer(
        &mut self,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) -> impl IntoElement {
        let (placeholder, note, state) = self.composer_state(target, cx);
        self.show_placeholder(placeholder, window, cx);
        self.shows_the_flash_round(window, cx);
        let message_card = self.message_card(target, cx);
        let asks = message_card.is_some();
        let prompt_cards = self.prompt_cards(target, cx);
        let can_shrink = asks || !prompt_cards.is_empty();
        let body = composer::body()
            .on_action(cx.listener(SessionView::escape))
            .when(asks, |body| body.min_h_0())
            .children(message_card)
            .child(self.text_field(state, asks, cx))
            .child(self.bottom_row(target, state, note, cx));
        let card = composer::card(self.composer_border(state, asks, cx), cx)
            .when(can_shrink, |card| card.min_h_0())
            .when(state.is_read_only(), |card| {
                card.bg(hsla(cx.palette().subtle)).shadow_none()
            })
            .children(prompt_cards)
            .children(self.guess(cx))
            .children(self.explain_back(cx))
            .children(self.review_card_of_a_push(cx))
            .children(self.asked_to_clear_one(cx))
            .children(self.shown_flash_round(cx))
            .child(body);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .when(can_shrink, |composer| composer.min_h_0())
            .children(self.how_clearing_ended(cx))
            .children(self.loop_cant_start(cx))
            .children(self.answer_not_saved(cx))
            .child(card)
            .children(self.composer_errors(cx))
    }

    fn show_placeholder(
        &mut self,
        placeholder: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if self.placeholder == placeholder {
            return;
        }
        self.placeholder = placeholder.clone();
        self.composer.update(cx, |composer, cx| {
            composer.set_placeholder(placeholder, window, cx)
        });
    }

    fn composer_border(&self, state: Composer, asks: bool, cx: &App) -> Hsla {
        let palette = cx.palette();
        if state == Composer::InItsCli {
            hsla(palette.border_strong)
        } else if asks {
            hsla(palette.tako_blue)
        } else if self.has_no_arms(cx) {
            layout::composer_border(cx)
        } else {
            hsla(palette.border)
        }
    }

    fn guess(&self, cx: &App) -> Option<AnyElement> {
        let card = &self.guess_card;
        let is_shown = card.read(cx).is_shown(cx) && !self.is_past_the_reader(cx);
        is_shown.then(|| card.clone().into_any_element())
    }

    fn explain_back(&self, cx: &App) -> Option<AnyElement> {
        let card = &self.explain_card;
        let is_in_the_thread = self.teaches_you(cx);
        (card.read(cx).is_shown(cx) && !is_in_the_thread).then(|| card.clone().into_any_element())
    }

    fn shown_flash_round(&self, cx: &App) -> Option<AnyElement> {
        let round = &self.flash_round;
        let is_shown = round.read(cx).is_shown();
        is_shown.then(|| round.clone().into_any_element())
    }

    fn review_card_of_a_push(&self, cx: &App) -> Option<AnyElement> {
        self.review_card.read(cx).card(cx)?;
        Some(self.review_card.clone().into_any_element())
    }

    fn text_field(&self, state: Composer, asks: bool, cx: &App) -> Div {
        let input = Textarea::new(&self.composer)
            .appearance(false)
            .disabled(state.is_off())
            .readonly(state.is_read_only());
        if asks {
            composer::text_field(input.text_role(TextRole::Body, cx), cx)
                .mt(-NOTES_MOVE_UP - Size::Medium.input_py())
        } else {
            composer::text_field(input, cx)
        }
    }

    fn bottom_row(
        &self,
        target: &Target,
        state: Composer,
        note: String,
        cx: &mut Context<SessionView>,
    ) -> Div {
        let model_button = self.model_button(target, state, cx);
        let view = cx.entity().downgrade();
        let on_send = move |window: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.send(window, cx)).ok();
        };
        let palette = cx.palette();
        let read_only_fill = if state == Composer::InItsCli {
            palette.fill
        } else {
            palette.border
        };
        let can_send = state.can_send() && !self.sending;
        div()
            .flex()
            .items_center()
            .gap_2()
            .children(model_button)
            .child(composer::note(note, cx))
            .child(
                composer::send_button(can_send, on_send, cx)
                    .when(state.is_read_only(), |send| send.bg(hsla(read_only_fill))),
            )
    }

    fn model_button(
        &self,
        target: &Target,
        state: Composer,
        cx: &mut Context<SessionView>,
    ) -> Option<AnyElement> {
        let your_model = self.connection.read(cx).your_model();
        let picker = Picker {
            is_off: state.is_read_only(),
            ..self.model_picker(self.live(cx)?.info(), your_model)
        };
        let picks = ModelPicks::new(
            cx.entity(),
            SessionView::refresh_agents,
            SessionView::pick_model,
        );
        let anchor = self.menu_anchor(target, cx);
        Some(model_picker::render(picker, anchor, picks, cx).into_any_element())
    }

    fn composer_errors(&self, cx: &App) -> Vec<Div> {
        [
            ("composer-error", self.composer_error.clone()),
            ("push-error", self.push_trouble(cx)),
            ("model-error", self.model_error.clone()),
        ]
        .into_iter()
        .filter_map(|(selector, error)| Some(composer::error(selector, error?, cx)))
        .collect()
    }
}
