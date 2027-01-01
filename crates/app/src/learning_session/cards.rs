use gpui::{AnyElement, App, AppContext, Context, Entity, FocusHandle, IntoElement, Window};
use tako_protocol::task::Task;
use tako_protocol::types::SessionId;

use super::due::DueItems;
use super::pick::PickCard;
use super::pretest::PretestCard;
use super::step_card::{Shows, StepCard, what_shows};
use crate::connection::Connection;

pub struct LearningCards {
    pub pick: Entity<PickCard>,
    pub pretest: Entity<PretestCard>,
    pub due: Entity<DueItems>,
    pub step: Entity<StepCard>,
}

impl LearningCards {
    pub fn new<V: 'static>(
        connection: &Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> LearningCards {
        LearningCards {
            pick: cx.new(|cx| PickCard::new(connection.clone(), window, cx)),
            pretest: cx.new(|cx| PretestCard::new(connection.clone(), cx)),
            due: cx.new(|cx| DueItems::new(connection.clone(), cx)),
            step: cx.new(|_| StepCard::new(connection.clone())),
        }
    }

    pub fn show(&self, session: Option<&SessionId>, cx: &mut App) {
        let session = || session.cloned();
        self.pretest.update(cx, |card, cx| card.show(session(), cx));
        self.due.update(cx, |card, cx| card.show(session(), cx));
        self.step.update(cx, |card, cx| card.show(session(), cx));
    }

    pub fn follow(&self, window: &mut Window, cx: &mut App) -> Option<FocusHandle> {
        let pretest = self.pretest.update(cx, |card, cx| card.follow(window, cx));
        let due = self.due.update(cx, |card, cx| card.follow(window, cx));
        pretest.or(due)
    }

    pub fn shown(&self, task: &Task) -> Option<AnyElement> {
        Some(match what_shows(task)? {
            Shows::Pretest => self.pretest.clone().into_any_element(),
            Shows::DueItems => self.due.clone().into_any_element(),
            Shows::WhoReads | Shows::NoQuestions | Shows::NoPart | Shows::TheEnd => {
                self.step.clone().into_any_element()
            }
        })
    }
}
