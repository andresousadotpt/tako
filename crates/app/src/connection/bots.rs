use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::bot::{
    BotAllowParams, BotId, BotList, BotRuns, BotSendParams, BotSetOnParams, BotStarted,
    SandboxCheck,
};
use tako_protocol::types::Empty;
use tako_protocol::types::SessionId;

use super::Connection;

type Answer<T> = Task<Result<T, CallError>>;

impl Connection {
    pub fn list_bots(&self, cx: &mut Context<Connection>) -> Answer<BotList> {
        self.call(cx, |takod| takod.list_bots())
    }

    pub fn run_bot(&self, bot: BotId, cx: &mut Context<Connection>) -> Answer<BotStarted> {
        self.call(cx, move |takod| takod.run_bot(&bot))
    }

    pub fn list_bot_runs(&self, bot: BotId, cx: &mut Context<Connection>) -> Answer<BotRuns> {
        self.call(cx, move |takod| takod.bot_runs(&bot))
    }

    pub fn send_to_bot(
        &mut self,
        bot: BotId,
        text: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<BotStarted, CallError>> {
        self.call(cx, move |takod| {
            takod.send_to_bot(&BotSendParams { bot, text })
        })
    }

    pub fn allow_and_run_bot(
        &mut self,
        run: SessionId,
        what: Vec<String>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<BotStarted, CallError>> {
        self.call(cx, move |takod| {
            takod.allow_and_run_bot(&BotAllowParams { run, what })
        })
    }

    pub fn stop_bot(&self, bot: BotId, cx: &mut Context<Connection>) -> Answer<Empty> {
        self.call(cx, move |takod| takod.stop_bot(&bot))
    }

    pub fn set_bot_on(&self, bot: BotId, on: bool, cx: &mut Context<Connection>) -> Answer<Empty> {
        let params = BotSetOnParams { bot, on };
        self.call(cx, move |takod| takod.set_bot_on(&params))
    }

    pub fn check_sandbox(&self, cx: &mut Context<Connection>) -> Answer<SandboxCheck> {
        self.call(cx, |takod| takod.check_sandbox())
    }
}
