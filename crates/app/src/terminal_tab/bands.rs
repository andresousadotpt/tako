use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};
use jiff::Timestamp;
use tako_protocol::arm::ArmId;

use super::{FailedStart, ItemKey, TerminalTab, close_label};
use crate::labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::{ASK_AN_AGENT, error_box};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 44.;

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    Error,
}

impl TerminalTab {
    pub(super) fn band(&self, cx: &Context<TerminalTab>) -> Option<AnyElement> {
        if let Some(notice) = self.room().and_then(|room| room.notice.clone()) {
            return Some(self.shown_band("terminal-notice", notice, Tone::Error, vec![], cx));
        }
        let listed = self.picked_terminal(cx)?;
        if listed.ended_in_a_crash() {
            return Some(self.crash_band(cx));
        }
        if self.is_lost() {
            let again = button(
                "terminal-try-again",
                labels::TRY_AGAIN,
                ButtonKind::Primary,
                cx,
            )
            .debug_selector(|| "terminal-try-again".to_string())
            .on_click(cx.listener(|tab, _, _, cx| tab.try_again(cx)));
            let lost = labels::LOST_TERMINAL.to_string();
            return Some(self.shown_band("terminal-lost", lost, Tone::Error, vec![again], cx));
        }
        let exit = listed.terminal.exit?;
        let ended = self.cli_of(&listed, cx).map_or_else(
            || labels::shell_ended(exit),
            |cli| labels::cli_ended(exit, &cli.agent, &cli.arm),
        );
        let item = ItemKey::Terminal(listed.key);
        let close =
            close_button(cx).on_click(cx.listener(move |tab, _, _, cx| tab.close(&item, cx)));
        Some(self.shown_band("terminal-ended", ended, Tone::Plain, vec![close], cx))
    }

    fn crash_band(&self, cx: &Context<TerminalTab>) -> AnyElement {
        let ended: Vec<Option<&ArmId>> = self
            .terminals(cx)
            .iter()
            .filter(|listed| listed.ended_in_a_crash())
            .map(|listed| listed.terminal.arm.as_ref())
            .collect();
        let message = labels::takod_crashed(&ended);
        let folder = self
            .picked_terminal(cx)
            .map(|listed| listed.terminal.folder)
            .unwrap_or_default();
        let about = message.clone();
        let ask = ask_button(cx).on_click(cx.listener(move |tab, _, _, cx| {
            tab.ask_about(folder.clone(), about.clone(), Timestamp::now(), cx)
        }));
        let close = close_button(cx)
            .on_click(cx.listener(|tab, _, _, cx| tab.close_what_the_crash_ended(cx)));
        self.shown_band("terminal-crash", message, Tone::Error, vec![ask, close], cx)
    }

    fn shown_band(
        &self,
        id: &'static str,
        text: String,
        tone: Tone,
        buttons: Vec<Stateful<Div>>,
        cx: &Context<TerminalTab>,
    ) -> AnyElement {
        let palette = cx.palette();
        let (background, border, color) = match tone {
            Tone::Plain => (palette.subtle, palette.border, palette.text_soft),
            Tone::Error => (palette.error_box, palette.error_border, palette.error),
        };
        let ask_error = self.ask_error.clone().filter(|_| tone == Tone::Error);
        div()
            .debug_selector(move || id.to_string())
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_3()
            .min_h(px(HEIGHT))
            .pl_4()
            .pr_3()
            .py(px(7.))
            .bg(hsla(background))
            .border_t_1()
            .border_color(hsla(border))
            .child(message(text, ask_error, cx).text_color(hsla(color)))
            .child(div().flex().flex_none().gap_2().children(buttons))
            .into_any_element()
    }

    pub(super) fn failed_start(
        &self,
        failed: &FailedStart,
        cx: &Context<TerminalTab>,
    ) -> AnyElement {
        let (folder, about, at) = (failed.folder.clone(), failed.message.clone(), failed.at);
        let ask =
            ask_button(cx).on_click(cx.listener(move |tab, _, _, cx| {
                tab.ask_about(folder.clone(), about.clone(), at, cx)
            }));
        let text = message(failed.message.clone(), self.ask_error.clone(), cx);
        div()
            .debug_selector(|| "failed-start".to_string())
            .flex_1()
            .min_h_0()
            .p_4()
            .child(
                error_box(div().child(text), vec![ask], cx)
                    .rounded(px(8.))
                    .py(px(17.))
                    .pl(px(15.))
                    .pr(px(11.)),
            )
            .into_any_element()
    }
}

fn message(text: String, ask_error: Option<String>, cx: &Context<TerminalTab>) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(3.))
        .text_role(TextRole::Body, cx)
        .child(SharedString::from(text))
        .children(ask_error.map(|error| {
            div()
                .debug_selector(|| "terminal-ask-error".to_string())
                .text_role(TextRole::Detail, cx)
                .child(error)
        }))
}

fn close_button(cx: &Context<TerminalTab>) -> Stateful<Div> {
    button("terminal-close", close_label(), ButtonKind::Secondary, cx)
        .debug_selector(|| "terminal-close".to_string())
}

fn ask_button(cx: &Context<TerminalTab>) -> Stateful<Div> {
    button("terminal-ask", ASK_AN_AGENT, ButtonKind::Secondary, cx)
        .debug_selector(|| "terminal-ask".to_string())
}
