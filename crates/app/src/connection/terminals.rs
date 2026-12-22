use std::sync::Arc;

use gpui::{AppContext, Context, Task};
use tako_app::terminal::{Channel, TerminalKey, TerminalLists};
use tako_protocol::CallError;
use tako_protocol::terminal::{GridSize, TerminalChanged, TerminalOpenParams};
use tako_protocol::types::{Empty, HelloResult, SessionId, TerminalId};

use super::Connection;
use crate::theme;

impl Connection {
    pub fn terminals(&self) -> &TerminalLists {
        &self.terminals
    }

    pub fn list_terminals(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let listing = session.clone();
        let list = self.call(cx, move |takod| takod.list_terminals(&listing));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let terminals = list.await?.terminals;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return Err(CallError::Closed);
                }
                connection.terminals_changed(TerminalChanged { session, terminals }, cx);
                Ok(())
            })
            .unwrap_or(Err(CallError::Closed))
        })
    }

    pub fn open_terminal(
        &mut self,
        params: TerminalOpenParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<TerminalKey, CallError>> {
        let opening = self.call(cx, move |takod| takod.open_terminal(&params));
        cx.spawn(async move |this, cx| {
            let opened = opening.await?;
            this.update(cx, |connection, cx| {
                let key = connection.terminals.key_of(&opened.terminal);
                connection.terminals.add(opened);
                cx.notify();
                key
            })
            .map_err(|_| CallError::Closed)
        })
    }

    pub fn close_terminal(
        &mut self,
        session: SessionId,
        key: TerminalKey,
        cx: &mut Context<Connection>,
    ) {
        let is_gone = self
            .terminals
            .find(&session, &key)
            .is_none_or(|listed| listed.is_gone);
        self.terminals.remove(&session, &key);
        cx.notify();
        if !is_gone {
            self.call(cx, move |takod| takod.close_terminal(&key.terminal))
                .detach();
        }
    }

    pub fn clear_terminal(&mut self, terminal: TerminalId, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.clear_terminal(&terminal))
            .detach();
    }

    pub fn resize_terminal(
        &mut self,
        terminal: TerminalId,
        size: GridSize,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.resize_terminal(&terminal, size))
    }

    pub fn attach_terminal(
        &self,
        terminal: TerminalId,
        size: GridSize,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Channel, String>> {
        let connector = Arc::clone(&self.connector);
        cx.background_spawn(async move { connector.attach_terminal(&terminal, size) })
    }

    pub(super) fn terminals_changed(
        &mut self,
        changed: TerminalChanged,
        cx: &mut Context<Connection>,
    ) {
        self.terminals.replace(changed);
        cx.notify();
    }

    pub(super) fn meet_takod(&mut self, hello: &HelloResult, cx: &mut Context<Connection>) {
        self.terminals.meet_takod(hello.pid, self.takod_crashed);
        self.takod_crashed = false;
        self.terminal_colors = None;
        self.send_terminal_colors(cx);
    }

    pub(super) fn send_terminal_colors(&mut self, cx: &mut Context<Connection>) {
        let colors = theme::terminal_colors(cx);
        if self.takod.is_none() || self.terminal_colors.replace(colors) == Some(colors) {
            return;
        }
        self.call(cx, move |takod| takod.set_terminal_colors(&colors))
            .detach();
    }
}
