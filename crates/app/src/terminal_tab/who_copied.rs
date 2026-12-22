use gpui::Context;
use tako_app::terminal::TerminalKey;

use super::TerminalTab;
use crate::labels;

pub struct NamingWhoCopied {
    key: TerminalKey,
    lines: usize,
}

impl TerminalTab {
    pub(super) fn name_who_copied(
        &mut self,
        key: TerminalKey,
        lines: usize,
        cx: &mut Context<TerminalTab>,
    ) {
        let is_asking = self
            .naming_who_copied
            .replace(NamingWhoCopied { key, lines })
            .is_some();
        let Some(session) = self.session.clone().filter(|_| !is_asking) else {
            return;
        };
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_terminals(session, cx));
        cx.spawn(async move |tab, cx| {
            let _ = listing.await;
            tab.update(cx, |tab, cx| tab.say_who_copied(cx)).ok();
        })
        .detach();
    }

    fn say_who_copied(&mut self, cx: &mut Context<TerminalTab>) {
        let Some(copied) = self.naming_who_copied.take() else {
            return;
        };
        let program = self
            .running(&copied.key, cx)
            .and_then(|listed| listed.terminal.program.clone());
        let text = labels::program_copied(program.as_deref(), copied.lines);
        if let Some(attachment) = self.attachment_of(&copied.key) {
            let view = attachment.view.clone();
            view.update(cx, |view, cx| view.show_copy_notice(text, cx));
        }
    }
}
