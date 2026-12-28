mod brain_map;
mod dialog;
pub mod row;

use gpui::{App, Context, Entity, EventEmitter, FocusHandle, Subscription, Task, Window};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::CallError;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::types::Empty;

use crate::connection::Connection;
use crate::labels::in_your_time;
use crate::link_state::LinkState;
use crate::session_view::AskAnAgent;
use crate::settings_page::labels::reset as labels;

struct Asking {
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

enum Reset {
    NotYet,
    Running,
    Done,
    Failed(String),
}

pub struct ResetLearnerModel {
    connection: Entity<Connection>,
    knows_you: Option<bool>,
    looking: Option<Task<()>>,
    resetting: Option<Task<()>>,
    asking: Option<Asking>,
    reset: Reset,
    ask_error: Option<String>,
    _subscription: Subscription,
}

impl EventEmitter<AskAnAgent> for ResetLearnerModel {}

impl ResetLearnerModel {
    pub fn new(
        connection: Entity<Connection>,
        cx: &mut Context<ResetLearnerModel>,
    ) -> ResetLearnerModel {
        let subscription = cx.observe(&connection, |_, _, cx| cx.notify());
        ResetLearnerModel {
            connection,
            knows_you: None,
            looking: None,
            resetting: None,
            asking: None,
            reset: Reset::NotYet,
            ask_error: None,
            _subscription: subscription,
        }
    }

    pub fn look(&mut self, cx: &mut Context<ResetLearnerModel>) {
        let looking = self
            .connection
            .update(cx, |connection, cx| connection.learner_state(cx));
        self.looking = Some(cx.spawn(async move |reset, cx| {
            let knows_you = looking.await.ok().map(|state| state.knows_you);
            reset
                .update(cx, |reset, cx| {
                    reset.knows_you = knows_you;
                    cx.notify();
                })
                .ok();
        }));
    }

    pub fn forget(&mut self) {
        if !matches!(self.reset, Reset::Running) {
            self.reset = Reset::NotYet;
        }
        self.knows_you = None;
        self.looking = None;
        self.asking = None;
        self.ask_error = None;
    }

    fn can_reset(&self, cx: &App) -> bool {
        self.knows_you == Some(true) && self.connection.read(cx).state() == LinkState::Connected
    }

    pub fn ask(&mut self, window: &mut Window, cx: &mut Context<ResetLearnerModel>) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.asking = Some(Asking {
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<ResetLearnerModel>) {
        let asking = self.asking.take();
        if let Some(before) = asking.and_then(|asking| asking.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    pub fn reset(&mut self, cx: &mut Context<ResetLearnerModel>) {
        let resetting = self
            .connection
            .update(cx, |connection, cx| connection.reset_the_learner(cx));
        self.ask_error = None;
        self.reset = Reset::Running;
        self.resetting = Some(cx.spawn(async move |reset, cx| {
            let done = resetting.await;
            reset.update(cx, |reset, cx| reset.ended(done, cx)).ok();
        }));
        cx.notify();
    }

    fn ended(&mut self, done: Result<Empty, CallError>, cx: &mut Context<ResetLearnerModel>) {
        self.reset = match done {
            Ok(_) => Reset::Done,
            Err(error) => Reset::Failed(error.to_string()),
        };
        cx.notify();
    }

    fn ask_an_agent(&self, why: String, cx: &mut Context<ResetLearnerModel>) {
        cx.emit(AskAnAgent {
            source: ErrorSource::Learner,
            shown: ShownError {
                message: labels::CANT_RESET.to_string(),
                output: why,
                at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: None,
        });
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<ResetLearnerModel>,
    ) {
        let own = error.filter(|(source, _)| *source == ErrorSource::Learner);
        self.ask_error = own.map(|(_, why)| why.clone());
        cx.notify();
    }
}
