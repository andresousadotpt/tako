use gpui::{
    AnyElement, App, Context, Div, Entity, IntoElement, ParentElement, Styled, Subscription, Task,
    Window, div, px,
};
use tako_protocol::CallError;
use tako_protocol::arm::ArmId;
use tako_protocol::learning_session::Learn;
use tako_protocol::trace::TraceReply;
use tako_protocol::types::SessionId;

use super::{SessionView, StartWith, Target};
use crate::editor::view::OpenInEditor;
use crate::explain_card::ExplainCard;
use crate::labels::learning_session::THE_PICK;
use crate::learning_session::cards::{FocusOn, LearningCards};
use crate::learning_session::explain::how_it_ended;
use crate::learning_session::pick::{PickCard, PickEvent};
use crate::learning_session::steps::{arm_to_show, is_before_you_learn};
use crate::learning_session::trace;
use crate::learning_session::{PickAnother, StartTheChange};
use crate::new_session::layout;

pub fn asks_what_to_learn(prompt: &str) -> bool {
    prompt.trim() == THE_PICK
}

pub(super) fn follow_the_cards(
    cards: &LearningCards,
    window: &mut Window,
    cx: &mut Context<SessionView>,
) -> Vec<Subscription> {
    vec![
        cx.observe(&cards.pick, |_, _, cx| cx.notify()),
        cx.observe(&cards.pretest, |view, _, cx| view.remeasure_the_task(cx)),
        cx.observe(&cards.due, |view, _, cx| view.remeasure_the_task(cx)),
        cx.observe(&cards.step, |view, _, cx| view.remeasure_the_task(cx)),
        cx.observe(&cards.trace, |view, _, cx| view.remeasure_the_task(cx)),
        cx.subscribe_in(&cards.pick, window, SessionView::the_pick_did),
        cx.subscribe_in(
            &cards.pretest,
            window,
            |view, _, file: &OpenInEditor, window, cx| view.open_file(file.clone(), window, cx),
        ),
        cx.subscribe_in(
            &cards.step,
            window,
            |view, _, _: &PickAnother, window, cx| view.opens_the_pick(None, window, cx),
        ),
        cx.subscribe(&cards.step, |view, _, change: &StartTheChange, cx| {
            view.starts_the_change(change.0.clone(), cx)
        }),
    ]
}

impl SessionView {
    pub(super) fn opens_the_pick(
        &mut self,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if let Some(session) = self.session.clone() {
            self.learning
                .pick
                .update(cx, |pick, cx| pick.open(session, agent, window, cx));
        }
    }

    pub(super) fn start_with_the_pick(
        &mut self,
        session: SessionId,
        agent: Option<String>,
        loading: Task<Result<(), CallError>>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        cx.spawn_in(window, async move |view, cx| {
            let loaded = loading.await;
            view.update_in(cx, |view, window, cx| {
                if view.session.as_ref() != Some(&session) {
                    return;
                }
                match loaded {
                    Ok(_) => view.opens_the_pick(agent, window, cx),
                    Err(error) => view.show_error(&error, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn pick_or_composer(
        &mut self,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) -> AnyElement {
        match self.shown_pick(cx) {
            Some(pick) => pick,
            None => self.composer(target, window, cx).into_any_element(),
        }
    }

    fn the_pick_did(
        &mut self,
        _: &Entity<PickCard>,
        event: &PickEvent,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        match event {
            PickEvent::Start { learn, agent } => {
                self.start_to_learn(learn.clone(), agent.clone(), window, cx)
            }
            PickEvent::Closed => self.focus_the_composer(window, cx),
        }
    }

    fn start_to_learn(
        &mut self,
        learn: Learn,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let agents = self.agents.clone();
        let starting = self.call_start_arm(&session, "", Some(learn), agent, &agents, cx);
        cx.spawn_in(window, async move |view, cx| {
            let started = match starting {
                Ok(starting) => starting.await.map_err(|error| error.to_string()),
                Err(error) => Err(error),
            };
            view.update_in(cx, |view, window, cx| {
                if started.is_ok() && view.session.as_ref() == Some(&session) {
                    view.picked = None;
                    view.clear_the_composer(window, cx);
                    view.sync(cx);
                }
                view.tell_the_pick(&session, started.map(|_| ()), cx);
            })
            .ok();
        })
        .detach();
    }

    fn clear_the_composer(&mut self, window: &mut Window, cx: &mut Context<SessionView>) {
        if asks_what_to_learn(&self.composer.read(cx).value()) {
            self.composer
                .update(cx, |composer, cx| composer.set_value("", window, cx));
        }
    }

    fn tell_the_pick(
        &self,
        session: &SessionId,
        result: Result<(), String>,
        cx: &mut Context<SessionView>,
    ) {
        self.learning
            .pick
            .update(cx, |pick, cx| pick.has_started(session, result, cx));
    }

    pub(super) fn shown_pick(&self, cx: &App) -> Option<AnyElement> {
        let pick = &self.learning.pick;
        let is_open = pick.read(cx).is_open_in(self.session.as_ref());
        is_open.then(|| pick.clone().into_any_element())
    }

    pub(super) fn pick_in_an_empty_session(pick: AnyElement) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .p_8()
            .child(div().w_full().max_w(px(layout::WIDTH)).child(pick))
    }

    pub(super) fn teaches_you(&self, cx: &App) -> bool {
        self.task(cx).is_some_and(|task| task.learning.is_some())
    }

    pub(super) fn is_past_the_reader(&self, cx: &App) -> bool {
        let own = self.task(cx).and_then(|task| task.learning.as_ref());
        own.is_some_and(|own| own.has_no_path || own.trace.is_some())
    }

    pub(super) fn hides_every_arm(&self, cx: &App) -> bool {
        self.task(cx).is_some_and(is_before_you_learn)
    }

    pub(super) fn arm_that_teaches(&self, cx: &App) -> Option<Target> {
        let arm = arm_to_show(self.task(cx)?)?;
        let is_here = self.live(cx)?.arm_info(arm).is_some();
        is_here.then(|| Target::Arm(arm.clone()))
    }

    pub fn learning_card(&self, cx: &App) -> Option<AnyElement> {
        self.learning.shown(self.task(cx)?)
    }

    pub fn explain_card(&self) -> &Entity<ExplainCard> {
        &self.explain_card
    }

    pub(super) fn how_the_lesson_ended(&self, cx: &App) -> Option<AnyElement> {
        how_it_ended(self.task(cx)?, &self.learning.step, cx)
    }

    pub(super) fn follow_the_lesson(&mut self, window: &mut Window, cx: &mut Context<SessionView>) {
        let new = self.learning.follow(window, cx);
        match new.filter(|_| !self.is_typing(window, cx)) {
            Some(FocusOn::This(focus)) => focus.focus(window, cx),
            Some(FocusOn::TheComposer) => self.focus_the_composer(window, cx),
            None => {}
        }
    }

    fn starts_the_change(&self, change: String, cx: &mut Context<SessionView>) {
        let folders = self.folders(cx).to_vec();
        cx.emit(StartWith {
            folders,
            prompt: change,
        });
    }

    pub(super) fn answers_the_hop(&mut self, file: usize, cx: &mut Context<SessionView>) {
        self.learning.trace.update(cx, |card, cx| {
            card.answers(TraceReply::ItsHere { file }, cx)
        });
        self.side_pane.update(cx, |pane, cx| {
            if pane.is_in_one_column() {
                pane.open_thread(cx);
            }
        });
    }

    pub(super) fn asks_for_the_next_hop(&self, cx: &App) -> bool {
        self.task(cx).is_some_and(trace::asks)
    }

    pub(super) fn skip_the_trace(
        &mut self,
        _: &trace::SkipTheRest,
        _: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if !self.closes_the_file_on_the_map(cx) {
            self.skips_the_trace(cx);
        }
    }

    pub(super) fn closes_the_file_on_the_map(&self, cx: &mut Context<SessionView>) -> bool {
        self.side_pane
            .update(cx, |pane, cx| pane.closes_the_file(cx))
    }

    pub(super) fn skips_the_trace(&self, cx: &mut Context<SessionView>) {
        if self.composer.read(cx).value().is_empty() {
            self.learning
                .trace
                .update(cx, |card, cx| card.skips_the_rest(cx));
        }
    }

    pub(super) fn answer_or_ask(
        &mut self,
        session: SessionId,
        arm: ArmId,
        text: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let reply = TraceReply::Words { text: text.clone() };
        let Some(params) = self.learning.trace.read(cx).params_of(reply, cx) else {
            return self.prompt_arm(session, arm, text, window, cx);
        };
        let answering = self
            .connection
            .update(cx, |connection, cx| connection.answer_trace(params, cx));
        self.sending = true;
        cx.spawn_in(window, async move |view, cx| {
            let answered = answering.await;
            view.update_in(cx, |view, window, cx| {
                view.sending = false;
                match answered {
                    Ok(told) if !told.is_an_answer && view.session.as_ref() == Some(&session) => {
                        view.prompt_arm(session, arm, text, window, cx)
                    }
                    told => view.sent(&session, text, told.map(|_| None), window, cx),
                }
            })
            .ok();
        })
        .detach();
    }
}
