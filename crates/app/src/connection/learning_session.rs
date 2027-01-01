use gpui::{Context, Task};
use tako_protocol::learning_session::{
    LearningSuggestParams, LearningSuggestResult, TaskDueParams, TaskPretestParams, TaskTimeParams,
    TimeReply,
};
use tako_protocol::note::NoteId;
use tako_protocol::task::{Task as TakoTask, TaskId};
use tako_protocol::trace::{TaskTraceParams, TaskTraceResult};
use tako_protocol::types::{Empty, SessionId};
use tako_protocol::{CallError, Takod};

use super::Connection;

pub type OfTask = (SessionId, TaskId);

impl Connection {
    pub fn suggest_learning(
        &self,
        params: LearningSuggestParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearningSuggestResult, CallError>> {
        self.call(cx, move |takod| takod.suggest_learning(&params))
    }

    pub fn dismiss_learning(
        &self,
        note: NoteId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.dismiss_learning(&note))
    }

    pub fn answer_pretest(
        &mut self,
        params: TaskPretestParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        let of = (params.session.clone(), params.task.clone());
        self.call_after_the_time(of, cx, move |takod| takod.answer_pretest(&params))
    }

    pub fn answer_trace(
        &mut self,
        params: TaskTraceParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<TaskTraceResult, CallError>> {
        let of = (params.session.clone(), params.task.clone());
        self.call_after_the_time(of, cx, move |takod| takod.answer_trace(&params))
    }

    pub fn turn_the_limit_off(
        &self,
        session: SessionId,
        task: TaskId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        let params = TaskTimeParams {
            session,
            task,
            reply: TimeReply::KeepGoing,
        };
        self.call(cx, move |takod| takod.use_learning_time(&params))
    }

    pub fn learning_time(&self, task: &TakoTask) -> u32 {
        let known = task.learning.as_ref().map(|own| own.time);
        let known = known.unwrap_or_default();
        self.learning_time.used(&task.session, &task.task, known)
    }

    pub fn a_second_of_learning(
        &mut self,
        session: &SessionId,
        task: &TaskId,
        cx: &mut Context<Connection>,
    ) {
        if self.learning_time.add_a_second(session, task) {
            self.send_the_learning_time((session.clone(), task.clone()), cx);
        }
    }

    pub fn send_the_learning_time(&mut self, of: OfTask, cx: &mut Context<Connection>) {
        let time = self.take_the_time(&of);
        self.after_the_time(time, cx, |_| Ok(())).detach();
    }

    pub(super) fn call_after_the_time<R: Send + 'static>(
        &mut self,
        of: OfTask,
        cx: &mut Context<Connection>,
        call: impl FnOnce(&dyn Takod) -> Result<R, CallError> + Send + 'static,
    ) -> Task<Result<R, CallError>> {
        let time = self.take_the_time(&of);
        self.after_the_time(time, cx, call)
    }

    fn take_the_time(&mut self, (session, task): &OfTask) -> Option<TaskTimeParams> {
        let info = self.live.session(session)?.info();
        let own = info.task.as_ref().filter(|own| own.task == *task)?;
        let known = own.learning.as_ref()?.time;
        self.learning_time.take(session, task, known)
    }

    fn after_the_time<R: Send + 'static>(
        &self,
        time: Option<TaskTimeParams>,
        cx: &mut Context<Connection>,
        call: impl FnOnce(&dyn Takod) -> Result<R, CallError> + Send + 'static,
    ) -> Task<Result<R, CallError>> {
        let Some(time) = time else {
            return self.call(cx, call);
        };
        let sent = time.clone();
        let calling = self.call(cx, move |takod| {
            let counted = takod.use_learning_time(&sent).is_ok();
            Ok((counted, call(takod)))
        });
        cx.spawn(async move |connection, cx| {
            let (counted, result) = calling.await.unwrap_or_else(|error| (false, Err(error)));
            if !counted {
                connection
                    .update(cx, |connection, _| {
                        connection.learning_time.wasnt_sent(time)
                    })
                    .ok();
            }
            result
        })
    }

    pub fn end_due_items(
        &mut self,
        params: TaskDueParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        let of = (params.session.clone(), params.task.clone());
        self.call_after_the_time(of, cx, move |takod| takod.end_due_items(&params))
    }
}
