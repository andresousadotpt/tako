use gpui::{App, Context, Entity};
use tako_protocol::session::SessionInfo;
use tako_protocol::task::{LoopRunState, TaskId};
use tako_protocol::types::SessionId;

use super::SessionView;
use crate::debt_reminder::DebtReminder;
use crate::flash_round::at_work::{has_an_open_compare, who_works};

impl SessionView {
    pub fn debt_reminder(&self) -> &Entity<DebtReminder> {
        &self.debt_reminder
    }

    pub(super) fn reminds_you_of_debt(&self, cx: &App) -> bool {
        let reminder = self.debt_reminder.read(cx);
        self.task(cx)
            .is_some_and(|task| reminder.is_for(&task.task))
    }

    pub(super) fn follow_the_debt(
        &mut self,
        session: &SessionId,
        asks_about_trust: bool,
        cx: &mut Context<SessionView>,
    ) {
        if asks_about_trust || self.asks_you_something(session, cx) {
            return;
        }
        if let Some(task) = self
            .live(cx)
            .and_then(|live| task_that_is_over(live.info()))
        {
            self.debt_reminder
                .update(cx, |reminder, cx| reminder.the_task_is_over(task, cx));
        }
    }
}

fn task_that_is_over(info: &SessionInfo) -> Option<TaskId> {
    let task = info.task.as_ref()?;
    let is_done = task.run.as_ref()?.state == LoopRunState::Done;
    let is_over = is_done && who_works(info).is_none() && !has_an_open_compare(info);
    is_over.then(|| task.task.clone())
}
