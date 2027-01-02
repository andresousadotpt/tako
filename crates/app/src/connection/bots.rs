use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::bot::{
    BotAllowParams, BotId, BotList, BotMemory, BotMemoryParams, BotRuns, BotSendParams,
    BotSetOnParams, BotStarted, DropFactParams, KeepFactParams, SandboxCheck, UndoMemoryParams,
};
use tako_protocol::types::Empty;
use tako_protocol::types::SessionId;

use tako_protocol::bot::setup::{
    BotAddParams, BotAdded, BotSaveParams, BotSaved, BotSetFaceParams, ChangeFactParams,
    ForgetFactParams,
};
use tako_protocol::mcp_server::McpServerList;

use super::Connection;

type Answer<T> = Task<Result<T, CallError>>;

impl Connection {
    pub fn list_bots(&self, cx: &mut Context<Connection>) -> Answer<BotList> {
        self.call(cx, |takod| takod.list_bots())
    }

    pub fn run_bot(&self, bot: BotId, cx: &mut Context<Connection>) -> Answer<BotStarted> {
        self.call(cx, move |takod| takod.run_bot(&bot))
    }

    pub fn add_bot(&self, bot: BotAddParams, cx: &mut Context<Connection>) -> Answer<BotAdded> {
        self.call(cx, move |takod| takod.add_bot(&bot))
    }

    pub fn save_bot(
        &self,
        change: BotSaveParams,
        cx: &mut Context<Connection>,
    ) -> Answer<BotSaved> {
        self.call(cx, move |takod| takod.save_bot(&change))
    }

    pub fn set_bot_face(
        &self,
        face: BotSetFaceParams,
        cx: &mut Context<Connection>,
    ) -> Answer<BotSaved> {
        self.call(cx, move |takod| takod.set_bot_face(&face))
    }

    pub fn delete_bot(&self, bot: BotId, cx: &mut Context<Connection>) -> Answer<Empty> {
        self.call(cx, move |takod| takod.delete_bot(&bot))
    }

    pub fn mcp_servers_of_bot(
        &self,
        bot: BotId,
        cx: &mut Context<Connection>,
    ) -> Answer<McpServerList> {
        self.call(cx, move |takod| takod.mcp_servers_of_bot(&bot))
    }

    pub fn set_secret(
        &self,
        name: String,
        secret: String,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.set_secret(&name, &secret))
    }

    pub fn list_bot_runs(&self, bot: BotId, cx: &mut Context<Connection>) -> Answer<BotRuns> {
        self.call(cx, move |takod| takod.bot_runs(&bot))
    }

    pub fn bot_memory(
        &self,
        bot: Option<BotId>,
        cx: &mut Context<Connection>,
    ) -> Answer<BotMemory> {
        self.call(cx, move |takod| takod.bot_memory(&BotMemoryParams { bot }))
    }

    pub fn keep_bot_fact(
        &self,
        fact: KeepFactParams,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.keep_bot_fact(&fact))
    }

    pub fn drop_bot_fact(
        &self,
        fact: DropFactParams,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.drop_bot_fact(&fact))
    }

    pub fn change_bot_fact(
        &self,
        fact: ChangeFactParams,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.change_bot_fact(&fact))
    }

    pub fn forget_bot_fact(
        &self,
        fact: ForgetFactParams,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.forget_bot_fact(&fact))
    }

    pub fn undo_bot_memory(
        &self,
        change: UndoMemoryParams,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.undo_bot_memory(&change))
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
