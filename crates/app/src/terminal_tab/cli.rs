use gpui::{App, Context, Task};
use tako_app::terminal::{ListedTerminal, TerminalKey};
use tako_protocol::CallError;
use tako_protocol::agent::shown_name;
use tako_protocol::arm::ArmId;
use tako_protocol::terminal::{TerminalOpenParams, TerminalStart};

use super::{ItemKey, TerminalTab};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub arm: ArmId,
    pub agent: String,
}

impl TerminalTab {
    pub fn show(&mut self, key: TerminalKey, cx: &mut Context<TerminalTab>) {
        self.pick(ItemKey::Terminal(key), cx);
    }

    pub fn open_arm(
        &mut self,
        arm: ArmId,
        cx: &mut Context<TerminalTab>,
    ) -> Task<Result<TerminalKey, CallError>> {
        let Some(session) = self.session.clone() else {
            return Task::ready(Err(CallError::Closed));
        };
        let picked = self.picked(cx);
        self.change_room(|room| room.picked = picked);
        let params = TerminalOpenParams {
            session,
            size: self.last_size,
            start: TerminalStart::Arm { arm },
        };
        self.connection
            .update(cx, |connection, cx| connection.open_terminal(params, cx))
    }

    pub fn open_sign_in(
        &mut self,
        agent: String,
        cx: &mut Context<TerminalTab>,
    ) -> Task<Result<TerminalKey, CallError>> {
        let Some(session) = self.session.clone() else {
            return Task::ready(Err(CallError::Closed));
        };
        let params = TerminalOpenParams {
            session,
            size: self.last_size,
            start: TerminalStart::SignIn { agent },
        };
        self.connection
            .update(cx, |connection, cx| connection.open_terminal(params, cx))
    }

    pub(super) fn cli_in(&self, key: &TerminalKey, cx: &App) -> Option<Cli> {
        let terminals = self.connection.read(cx).terminals();
        self.cli_of(terminals.find(self.session.as_ref()?, key)?, cx)
    }

    pub(super) fn cli_of(&self, listed: &ListedTerminal, cx: &App) -> Option<Cli> {
        let arm = listed.terminal.arm.clone()?;
        let connection = self.connection.read(cx);
        let session = connection.live_sessions().session(&listed.terminal.session);
        let agent = session.and_then(|live| live.arm_info(&arm)).map_or_else(
            || listed.terminal.title.clone(),
            |info| shown_name(connection.agents(), &info.agent).to_string(),
        );
        Some(Cli { arm, agent })
    }
}
