use gpui::{
    AnyElement, Context, Div, FocusHandle, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div,
};

use tako_app::terminal::TerminalKey;

use super::cli::Cli;
use super::{ItemKey, TerminalTab};
use crate::labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::dialog_rows;
use crate::parts::question::{QuestionDialog, question_dialog};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub enum Question {
    Paste { text: String },
    Close { key: TerminalKey, program: String },
    CloseCli { key: TerminalKey, cli: Cli },
}

pub struct Asking {
    question: Question,
    focus: FocusHandle,
}

impl TerminalTab {
    pub(super) fn ask(&mut self, question: Question, cx: &mut Context<TerminalTab>) {
        let focus = cx.focus_handle();
        self.wants_focus = Some(focus.clone());
        self.asking = Some(Asking { question, focus });
        cx.notify();
    }

    pub(super) fn forget_the_paste(&mut self) {
        let is_a_paste = |asking: &mut Asking| matches!(asking.question, Question::Paste { .. });
        self.asking.take_if(is_a_paste);
    }

    pub(super) fn forget_the_question_about_a_gone_terminal(
        &mut self,
        cx: &mut Context<TerminalTab>,
    ) {
        let question = self.asking.as_ref().map(|asking| &asking.question);
        let Some(Question::Close { key, .. } | Question::CloseCli { key, .. }) = question else {
            return;
        };
        if self.running(key, cx).is_none() {
            self.answer_no(cx);
        }
    }

    pub(super) fn answer_no(&mut self, cx: &mut Context<TerminalTab>) {
        self.asking = None;
        self.focus_terminal(cx);
        cx.notify();
    }

    pub(super) fn answer_yes(&mut self, cx: &mut Context<TerminalTab>) {
        let Some(asking) = self.asking.take() else {
            return;
        };
        match asking.question {
            Question::Paste { text } => {
                if let Some(attachment) = &self.attachment {
                    attachment.view.update(cx, |view, _| view.paste(text, true));
                }
            }
            Question::Close { key, .. } | Question::CloseCli { key, .. } => {
                self.close(&ItemKey::Terminal(key), cx)
            }
        }
        self.focus_terminal(cx);
        cx.notify();
    }

    pub(super) fn question(
        &self,
        window: &Window,
        cx: &Context<TerminalTab>,
    ) -> Option<AnyElement> {
        let asking = self.asking.as_ref()?;
        let shown = match &asking.question {
            Question::Paste { text } => self.paste_question(text, cx),
            Question::Close { program, .. } => close_question(
                labels::CLOSE_TERMINAL.into(),
                labels::closing_stops(program).into(),
                cx,
            ),
            Question::CloseCli { cli, .. } => close_question(
                labels::close_the_cli_of(&cli.arm).into(),
                labels::closing_stops_the_cli(&cli.agent, &cli.arm).into(),
                cx,
            ),
        };
        let tab = cx.weak_entity();
        let on_escape = move |_: &mut Window, cx: &mut gpui::App| {
            tab.update(cx, |tab, cx| tab.answer_no(cx)).ok();
        };
        Some(question_dialog(shown, &asking.focus, on_escape, window, cx))
    }

    fn paste_question(&self, text: &str, cx: &Context<TerminalTab>) -> QuestionDialog {
        let lines = shown_lines(text);
        QuestionDialog {
            id: "paste-question",
            title: labels::paste_lines(lines.len()).into(),
            text: labels::PASTE_RUNS_LINES.into(),
            rows: Some(dialog_rows(
                "paste-lines",
                lines.into_iter().map(|line| paste_line(line, cx)),
                cx,
            )),
            buttons: vec![
                button("paste-cancel", labels::CANCEL, ButtonKind::Secondary, cx)
                    .debug_selector(|| "paste-cancel".to_string())
                    .on_click(cx.listener(|tab, _, _, cx| tab.answer_no(cx))),
                button("paste-confirm", labels::PASTE, ButtonKind::Primary, cx)
                    .debug_selector(|| "paste-confirm".to_string())
                    .on_click(cx.listener(|tab, _, _, cx| tab.answer_yes(cx))),
            ],
        }
    }
}

fn close_question(
    title: SharedString,
    text: SharedString,
    cx: &Context<TerminalTab>,
) -> QuestionDialog {
    QuestionDialog {
        id: "close-question",
        title,
        text,
        rows: None,
        buttons: vec![
            button("keep-open", labels::KEEP_OPEN, ButtonKind::Secondary, cx)
                .debug_selector(|| "keep-open".to_string())
                .on_click(cx.listener(|tab, _, _, cx| tab.answer_no(cx))),
            button(
                "close-and-stop",
                labels::CLOSE_AND_STOP,
                ButtonKind::Danger,
                cx,
            )
            .debug_selector(|| "close-and-stop".to_string())
            .on_click(cx.listener(|tab, _, _, cx| tab.answer_yes(cx))),
        ],
    }
}

fn paste_line(line: String, cx: &Context<TerminalTab>) -> Div {
    div()
        .text_role(TextRole::Mono, cx)
        .text_color(hsla(cx.palette().text))
        .child(div().min_w_0().truncate().child(line))
}

fn shown_lines(text: &str) -> Vec<String> {
    let ended = text.strip_suffix(['\n', '\r']).unwrap_or(text);
    ended
        .replace("\r\n", "\n")
        .split(['\n', '\r'])
        .map(show_control_characters)
        .collect()
}

fn show_control_characters(line: &str) -> String {
    line.chars()
        .map(|character| match character {
            '\t' => ' ',
            '\u{0}'..='\u{1f}' => {
                char::from_u32(0x2400 + u32::from(character)).unwrap_or('\u{fffd}')
            }
            '\u{7f}'..='\u{9f}' => '\u{fffd}',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_break_at_the_end_adds_no_line() {
        assert_eq!(shown_lines("npm install\r\nnpm run dev\n").len(), 2);
        assert_eq!(shown_lines("npm install\n"), ["npm install"]);
    }

    #[test]
    fn a_hidden_control_character_shows() {
        assert_eq!(shown_lines("ls\u{1b}[201~rm"), ["ls␛[201~rm"]);
    }
}
