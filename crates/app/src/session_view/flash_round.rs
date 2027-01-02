use gpui::{Context, Focusable, Window};
use tako_protocol::practice::PracticeItem;
use tako_protocol::types::SessionId;

use super::SessionView;
use crate::flash_round::at_work::{asks_you, has_an_open_compare};

impl SessionView {
    pub(super) fn follow_the_flash_round(
        &mut self,
        session: &SessionId,
        asks_about_trust: bool,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.composer_is_drawn = false;
        let is_in_the_composer = self.composer.focus_handle(cx).is_focused(window);
        self.composer_keeps_the_focus &= is_in_the_composer;
        let asks = asks_about_trust || self.asks_you_something(session, cx);
        let gives_the_focus_back = self
            .flash_round
            .update(cx, |round, cx| round.hides(Some(session), asks, window, cx));
        if gives_the_focus_back {
            self.focus_the_composer(window, cx);
            self.composer_keeps_the_focus = true;
        }
    }

    pub fn start_a_flash_round(
        &mut self,
        session: &SessionId,
        item: PracticeItem,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let asks = self.asks_you_something(session, cx);
        self.composer_keeps_the_focus = false;
        self.flash_round.update(cx, |round, cx| {
            round.you_look_at(Some(session), asks, cx);
            round.starts_with(session, item, window, cx);
        });
    }

    pub(super) fn asks_you_something(
        &self,
        session: &SessionId,
        cx: &Context<SessionView>,
    ) -> bool {
        let sessions = self.connection.read(cx).live_sessions();
        sessions
            .session(session)
            .is_some_and(|live| asks_you(live.info()))
            || sessions.prompts(session).next().is_some()
            || self.keep_rule.read(cx).asks_in(session)
            || self.review_card.read(cx).card(cx).is_some()
            || self.clear_card.read(cx).asks()
    }

    pub(super) fn shows_the_flash_round(&mut self, window: &Window, cx: &mut Context<SessionView>) {
        self.composer_is_drawn = true;
        let is_quiet = self.is_a_quiet_moment(window, cx);
        self.flash_round.update(cx, |round, cx| {
            if window.is_window_active() {
                round.is_in_front_of_you(cx);
            }
            round.looks_for_a_quiet_moment(is_quiet, cx);
        });
    }

    fn is_a_quiet_moment(&self, window: &Window, cx: &Context<SessionView>) -> bool {
        let compares = self
            .live(cx)
            .is_some_and(|live| has_an_open_compare(live.info()));
        self.composer_is_drawn
            && window.is_window_active()
            && self.composer.read(cx).value().is_empty()
            && !self.is_typing(window, cx)
            && !compares
    }

    pub(super) fn asks_for_a_flash_round(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if self.is_a_quiet_moment(window, cx) {
            self.flash_round
                .update(cx, |round, cx| round.ask_for_an_offer(cx));
        }
    }
}
