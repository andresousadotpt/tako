use std::time::Duration;

use gpui::{Context, Window};
use tako_protocol::practice::PracticeOfferParams;
use tako_protocol::types::SessionId;

use super::{FlashRound, Place};
use crate::stopwatch::Stopwatch;

const IGNORED_AFTER: Duration = Duration::from_secs(30);

pub struct Offer {
    pub session: SessionId,
    pub items: usize,
    pub watch: Stopwatch,
}

impl FlashRound {
    pub fn looks_for_a_quiet_moment(&mut self, is_quiet: bool, cx: &mut Context<FlashRound>) {
        let is_time = is_quiet && self.may_ask(cx);
        self.waits_for_a_quiet_moment(is_time, cx);
    }

    fn may_ask(&self, cx: &Context<FlashRound>) -> bool {
        let is_free = self.offer.is_none() && self.round.is_none() && self.asking.is_none();
        let session = self.session.as_ref().filter(|_| is_free && !self.is_hidden);
        session.is_some_and(|session| {
            !self.asked_for.contains(session) && self.at_work(session, cx).is_some()
        })
    }

    pub fn ask_for_an_offer(&mut self, cx: &mut Context<FlashRound>) {
        let Some(session) = self.session.clone().filter(|_| self.may_ask(cx)) else {
            return;
        };
        self.asked_for.insert(session.clone());
        let params = PracticeOfferParams {
            session: session.clone(),
            seen: self.seen(),
        };
        let asking = self.connection.update(cx, |connection, cx| {
            connection.offer_flash_round(params, cx)
        });
        self.asking = Some(cx.spawn(async move |round, cx| {
            let offered = asking.await;
            round
                .update(cx, |round, cx| {
                    round.asking = None;
                    let items = offered.map_or(0, |offered| offered.items);
                    if items > 0 && round.at_work(&session, cx).is_some() {
                        round.offer = Some(Offer {
                            session,
                            items,
                            watch: Stopwatch::default(),
                        });
                        cx.notify();
                    }
                })
                .ok();
        }));
    }

    pub(super) fn follow_the_offer(&mut self, cx: &mut Context<FlashRound>) {
        let own = self.offer.as_ref().map(|offer| &offer.session);
        if own.is_none_or(|session| self.at_work(session, cx).is_some()) {
            return;
        }
        let now = cx.background_executor().now();
        if let Some(offer) = self.offer.take() {
            if offer.watch.shows(now) >= IGNORED_AFTER {
                self.is_a_skip(offer.session, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn starts(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) {
        if self.offer.is_some() && self.getting.is_none() {
            self.get_an_item(Place::Next, window, cx);
        }
    }

    pub(super) fn not_now(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) {
        if let Some(offer) = &self.offer {
            self.is_a_skip(offer.session.clone(), cx);
            self.ends(window, cx);
        }
    }
}
