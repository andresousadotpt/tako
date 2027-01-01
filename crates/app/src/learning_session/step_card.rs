use std::collections::BTreeSet;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Task, Window, div, px,
};
use tako_app::live_sessions::LiveSession;
use tako_app::transcript::{Entry, ToolEntry};
use tako_protocol::CallError;
use tako_protocol::arm::ArmId;
use tako_protocol::blank::{BlankReply, TaskBlankParams};
use tako_protocol::learning_session::{
    LearningSession, Pretest, PretestReply, TaskDueParams, TaskPretestParams,
};
use tako_protocol::task::{LoopRunState, Task as TakoTask};
use tako_protocol::trace::{Trace, TraceNow};
use tako_protocol::types::{Empty, SessionId};

use super::row::{Ground, row, says, small, title, trouble, with_buttons_below};
use super::steps::{Step, is_done, step_of, traces_a_path, waits_for_your_part};
use super::{PickAnother, StartTheChange};
use crate::connection::Connection;
use crate::labels::{learning_session as texts, trace};
use crate::parts::button::{ButtonKind, button};
use crate::parts::working::working;
use crate::practice_page::today;

const RESEARCHER: &str = "Researcher";
const READER: &str = "Reader";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    WhoReads,
    NoQuestions,
    Pretest,
    NoPart,
    Trace,
    DueItems,
    TheEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoesOn {
    WithNoQuestions,
    WithNoPart,
    AfterTheRightAnswer,
}

pub fn what_shows(task: &TakoTask) -> Option<Shows> {
    let own = task.learning.as_ref()?;
    if is_done(task) {
        return own.ended.is_some().then_some(Shows::TheEnd);
    }
    let state = &task.run.as_ref()?.state;
    if matches!(state, LoopRunState::Stopped { .. }) {
        return None;
    }
    match step_of(task)? {
        Step::Pretest => Some(match own.pretest {
            None | Some(Pretest::Coming) => Shows::WhoReads,
            Some(Pretest::NotReady) => Shows::NoQuestions,
            Some(Pretest::Asks { .. } | Pretest::Shows { .. }) => Shows::Pretest,
        }),
        Step::DoIt if !waits_for_your_part(task) => None,
        Step::DoIt if own.has_no_part_for_you => Some(Shows::NoPart),
        Step::DoIt => has_a_trace_to_show(own).then_some(Shows::Trace),
        Step::Review => {
            let has_items = own.due.as_ref().is_some_and(|due| !due.is_empty());
            has_items.then_some(Shows::DueItems)
        }
        Step::Pick | Step::Explain | Step::Close => None,
    }
}

fn has_a_trace_to_show(own: &LearningSession) -> bool {
    let is_open = |trace: &Trace| trace.now != TraceNow::Over;
    own.has_no_path || own.trace.as_ref().is_some_and(is_open)
}

pub struct StepCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    is_sending: bool,
    trouble: Option<String>,
}

impl EventEmitter<PickAnother> for StepCard {}

impl EventEmitter<StartTheChange> for StepCard {}

impl StepCard {
    pub fn new(connection: Entity<Connection>) -> StepCard {
        StepCard {
            connection,
            session: None,
            is_sending: false,
            trouble: None,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<StepCard>) {
        if self.session != session {
            self.session = session;
            self.is_sending = false;
            self.trouble = None;
            cx.notify();
        }
    }

    fn live<'a>(&self, cx: &'a App) -> Option<&'a LiveSession> {
        let sessions = self.connection.read(cx).live_sessions();
        sessions.session(self.session.as_ref()?)
    }

    fn goes_on(&mut self, how: GoesOn, cx: &mut Context<StepCard>) {
        let task = self.live(cx).and_then(|live| live.info().task.as_ref());
        let Some(task) = task.filter(|_| !self.is_sending) else {
            return;
        };
        let (session, task) = (task.session.clone(), task.task.clone());
        let here = session.clone();
        self.is_sending = true;
        self.trouble = None;
        let sending =
            self.connection
                .update(cx, |connection, cx| -> Task<Result<Empty, CallError>> {
                    match how {
                        GoesOn::WithNoQuestions => {
                            let reply = PretestReply::GoOn;
                            let params = TaskPretestParams {
                                session,
                                task,
                                reply,
                                seconds: 0,
                            };
                            connection.answer_pretest(params, cx)
                        }
                        GoesOn::WithNoPart => {
                            let reply = BlankReply::GoOn;
                            let params = TaskBlankParams {
                                session,
                                task,
                                reply,
                            };
                            connection.answer_blank(params, cx)
                        }
                        GoesOn::AfterTheRightAnswer => {
                            connection.end_due_items(TaskDueParams { session, task }, cx)
                        }
                    }
                });
        cx.notify();
        cx.spawn(async move |card, cx| {
            let sent = sending.await;
            card.update(cx, |card, cx| {
                if card.session.as_ref() != Some(&here) {
                    return;
                }
                card.is_sending = false;
                card.trouble = sent
                    .err()
                    .map(|error| texts::couldnt_go_on(&error.to_string()));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn trouble(&self) -> Option<&String> {
        self.trouble.as_ref()
    }

    pub fn is_sending(&self) -> bool {
        self.is_sending
    }

    fn one_line(
        &self,
        text: &'static str,
        how: GoesOn,
        selector: &'static str,
        cx: &Context<StepCard>,
    ) -> AnyElement {
        let text = div()
            .child(says(text, cx))
            .children(trouble(self.trouble.as_ref(), cx));
        let go_on = go_on_button(&cx.entity(), self.is_sending, how, cx);
        row(Ground::Ice, text, vec![go_on], cx)
            .debug_selector(move || selector.to_string())
            .into_any_element()
    }

    fn the_end(&self, own: &LearningSession, used: u32, cx: &Context<StepCard>) -> AnyElement {
        let Some(ended) = &own.ended else {
            return div().into_any_element();
        };
        let change = own.trace.as_ref().and_then(|own| own.first_change.clone());
        let last_line = match &change {
            Some(change) => trace::first_small_change(change),
            None => texts::items_made(ended, today()),
        };
        let text = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(title(texts::done_in(used), cx))
            .child(says(texts::how_it_moved(&own.topic, ended), cx))
            .child(small(last_line, cx));
        let new_session = button(
            "new-learning-session",
            texts::NEW_SESSION,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector(|| "new-learning-session".to_string())
        .on_click(cx.listener(|_, _, _, cx| cx.emit(PickAnother)));
        let card = match change {
            Some(change) => {
                let start_it = button("start-the-change", trace::START_IT, ButtonKind::Primary, cx)
                    .debug_selector(|| "start-the-change".to_string())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(StartTheChange(change.clone()));
                    }));
                let buttons = vec![start_it.into_any_element(), new_session.into_any_element()];
                with_buttons_below(Ground::Ice, text, buttons, cx)
            }
            None => row(Ground::Ice, text, vec![new_session.into_any_element()], cx),
        };
        card.py(px(12.))
            .debug_selector(|| "learning-is-done".to_string())
            .into_any_element()
    }
}

pub fn go_on_button(
    card: &Entity<StepCard>,
    is_sending: bool,
    how: GoesOn,
    cx: &App,
) -> AnyElement {
    let kind = if is_sending {
        ButtonKind::Waiting
    } else {
        ButtonKind::Primary
    };
    let card = card.clone();
    button("learning-go-on", texts::GO_ON, kind, cx)
        .debug_selector(|| "learning-go-on".to_string())
        .on_click(move |_, _, cx| card.update(cx, |card, cx| card.goes_on(how, cx)))
        .into_any_element()
}

fn who_reads(own: &LearningSession, live: &LiveSession, cx: &App) -> AnyElement {
    let task = live.info().task.as_ref();
    let run = task.and_then(|task| task.run.as_ref());
    let arm = run.and_then(|run| run.stages.iter().flat_map(|stage| &stage.arms).next());
    let traces = run.is_some_and(traces_a_path);
    let first_reads = if traces { READER } else { RESEARCHER };
    let name = arm.map_or(first_reads, |arm| arm.name.as_str());
    let (files, pages) = arm.map_or((0, 0), |arm| what_it_read(live, &arm.arm));
    let (does, what) = if traces {
        let files = trace::files_of_the_map(&own.topic, files);
        (trace::makes_a_map(name), files)
    } else {
        let read = texts::what_it_read(&own.topic, files, pages);
        (texts::finds_one_idea(name), read)
    };
    let text = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(div().flex_none().child(working(cx)))
        .child(
            div()
                .min_w_0()
                .child(title(does, cx))
                .child(small(what, cx)),
        );
    row(Ground::Plain, text, Vec::new(), cx)
        .min_h(px(58.))
        .debug_selector(|| "who-reads".to_string())
        .into_any_element()
}

pub fn what_it_read(live: &LiveSession, arm: &ArmId) -> (usize, usize) {
    let transcript = live.arm(arm);
    let entries = transcript.map_or(&[][..], |arm| arm.transcript().entries());
    let tools = || {
        entries.iter().filter_map(|entry| match entry {
            Entry::Tool(tool) => Some(tool),
            _ => None,
        })
    };
    let files = tools().flat_map(|tool| tool.locations.iter().map(|at| &at.path));
    let pages = tools().filter(|tool| opens_a_page(tool));
    let pages: BTreeSet<&str> = pages.map(|tool| tool.title.as_str()).collect();
    (files.collect::<BTreeSet<_>>().len(), pages.len())
}

fn opens_a_page(tool: &ToolEntry) -> bool {
    tool.kind == agent_client_protocol_schema::v1::ToolKind::Fetch
}

impl Render for StepCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<StepCard>) -> impl IntoElement {
        let Some(live) = self.live(cx) else {
            return div().into_any_element();
        };
        let task = live.info().task.as_ref();
        let own = task.and_then(|task| Some((task, task.learning.as_ref()?)));
        let Some((task, own)) = own else {
            return div().into_any_element();
        };
        match what_shows(task) {
            Some(Shows::WhoReads) => who_reads(own, live, cx),
            Some(Shows::NoQuestions) => self.one_line(
                texts::NO_QUESTIONS_FIRST,
                GoesOn::WithNoQuestions,
                "no-questions-first",
                cx,
            ),
            Some(Shows::NoPart) => self.one_line(
                texts::NO_PART_FOR_YOU,
                GoesOn::WithNoPart,
                "no-part-for-you",
                cx,
            ),
            Some(Shows::TheEnd) => {
                let used = self.connection.read(cx).learning_time(task);
                self.the_end(own, used, cx)
            }
            Some(Shows::Pretest | Shows::Trace | Shows::DueItems) | None => {
                div().into_any_element()
            }
        }
    }
}
