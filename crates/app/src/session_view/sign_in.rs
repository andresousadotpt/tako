use gpui::Context;
use tako_app::terminal::TerminalKey;
use tako_protocol::arm::ArmId;
use tako_protocol::session::ArmState;
use tako_protocol::terminal::TerminalExit;
use tako_protocol::types::SessionId;

use super::SessionView;
use crate::getting_an_agent::last_message;

pub struct SigningIn {
    session: SessionId,
    terminal: TerminalKey,
    arm: ArmId,
}

impl SessionView {
    pub fn open_sign_in(
        &mut self,
        agent: String,
        waiting: Option<ArmId>,
        cx: &mut Context<SessionView>,
    ) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.header_error = None;
        let tab = self.side_pane.read(cx).terminal().clone();
        let opening = tab.update(cx, |tab, cx| tab.open_sign_in(agent, cx));
        cx.spawn(async move |view, cx| {
            let opened = opening.await;
            view.update(cx, |view, cx| {
                match opened {
                    Ok(terminal) => {
                        view.signing_in = waiting.map(|arm| SigningIn {
                            session,
                            terminal: terminal.clone(),
                            arm,
                        });
                        view.terminal_box
                            .update(cx, |terminal_box, cx| terminal_box.show(terminal, cx));
                        view.send_if_it_ended_already(cx);
                    }
                    Err(error) => view.header_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn send_if_it_ended_already(&mut self, cx: &mut Context<SessionView>) {
        let ended = self.signing_in.as_ref().and_then(|signing_in| {
            let terminals = self.connection.read(cx).terminals();
            let listed = terminals.find(&signing_in.session, &signing_in.terminal)?;
            Some((listed.key.clone(), listed.terminal.exit?))
        });
        if let Some((terminal, exit)) = ended {
            self.terminal_exited(&terminal, exit, cx);
        }
    }

    pub(super) fn terminal_exited(
        &mut self,
        terminal: &TerminalKey,
        exit: TerminalExit,
        cx: &mut Context<SessionView>,
    ) {
        let ended = self
            .signing_in
            .take_if(|signing_in| &signing_in.terminal == terminal);
        if let Some(ended) = ended.filter(|_| exit == TerminalExit::Code(0)) {
            self.send_again(&ended, cx);
        }
    }

    fn send_again(&self, ended: &SigningIn, cx: &mut Context<SessionView>) {
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(&ended.session);
        let state = live
            .and_then(|live| live.arm_info(&ended.arm))
            .map(|info| info.state);
        let message = last_message(connection, &ended.session, &ended.arm);
        let arm = ended.arm.clone();
        self.connection
            .update(cx, |connection, cx| match (state, message) {
                (Some(ArmState::Failed), _) => connection.start_arm_again(arm, cx),
                (Some(ArmState::Running), Some(message)) => {
                    connection.prompt_arm(arm, message, cx).detach();
                }
                _ => {}
            });
    }
}
