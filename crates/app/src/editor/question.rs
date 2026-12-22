use gpui::{
    Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::types::SessionId;

use crate::editor::labels;
use crate::editor::open_files::{FileKey, UnsavedFile};
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::{dialog_box, over_the_window, title_line};
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 460.;
const LONGEST_LIST: f32 = 256.;
const ROW_HEIGHT: f32 = 34.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leaving {
    Editor,
    Window,
    App,
    AppAndArms,
    Session(SessionId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Save,
    DontSave,
}

pub struct Answered {
    pub leaving: Leaving,
    pub files: Vec<FileKey>,
    pub answer: Answer,
}

struct Asking {
    leaving: Leaving,
    files: Vec<UnsavedFile>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

#[derive(Default)]
pub struct SaveQuestion {
    asking: Option<Asking>,
}

impl EventEmitter<Answered> for SaveQuestion {}

impl SaveQuestion {
    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    #[cfg(test)]
    pub fn files(&self) -> Vec<String> {
        let files = self.asking.iter().flat_map(|asking| &asking.files);
        files.map(|file| file.path.to_string()).collect()
    }

    pub fn ask(
        &mut self,
        leaving: Leaving,
        files: Vec<UnsavedFile>,
        window: &mut Window,
        cx: &mut Context<SaveQuestion>,
    ) {
        if self.asking.is_some() {
            return;
        }
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.asking = Some(Asking {
            leaving,
            files,
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<SaveQuestion>) -> Option<Asking> {
        let asking = self.asking.take()?;
        if let Some(before) = &asking.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        Some(asking)
    }

    fn answer(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<SaveQuestion>) {
        if let Some(asking) = self.close(window, cx) {
            cx.emit(Answered {
                leaving: asking.leaving,
                files: asking.files.into_iter().map(|file| file.key).collect(),
                answer,
            });
        }
    }
}

fn question(asking: &Asking, cx: &Context<SaveQuestion>) -> impl IntoElement {
    let title = labels::save_your_text(asking.files.len());
    dialog_box("save-question", WIDTH, cx)
        .child(title_line(cx).child(title))
        .track_focus(&asking.focus)
        .on_key_down(cx.listener(|question, event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "escape" => {
                    question.close(window, cx);
                }
                "enter" => question.answer(Answer::Save, window, cx),
                _ => {}
            }
        }))
        .child(labels::YOU_LOSE_WHAT_YOU_TYPED)
        .child(files(&asking.files, cx))
        .child(buttons(cx))
}

fn files(files: &[UnsavedFile], cx: &Context<SaveQuestion>) -> impl IntoElement {
    let palette = cx.palette();
    let border = hsla(palette.border);
    div()
        .id("unsaved-files")
        .flex()
        .flex_col()
        .max_h(px(LONGEST_LIST))
        .overflow_y_scroll()
        .rounded(px(8.))
        .border_1()
        .border_color(border)
        .bg(hsla(palette.background))
        .children(files.iter().enumerate().map(|(place, file)| {
            let row = div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .h(px(ROW_HEIGHT))
                .px_3()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(repo_badge(&file.badge, BadgeSize::Medium, cx))
                .child(div().min_w_0().truncate().child(file.path.clone()));
            if place > 0 {
                row.border_t_1().border_color(border)
            } else {
                row
            }
        }))
}

fn buttons(cx: &Context<SaveQuestion>) -> impl IntoElement {
    let secondary = |id: &'static str, label: &'static str| {
        button(id, label, ButtonKind::Secondary, cx).debug_selector(move || id.to_string())
    };
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .child(secondary("dont-save", labels::DONT_SAVE).on_click(
            cx.listener(|question, _, window, cx| question.answer(Answer::DontSave, window, cx)),
        ))
        .child(
            secondary("cancel-leaving", crate::labels::CANCEL).on_click(cx.listener(
                |question, _, window, cx| {
                    question.close(window, cx);
                },
            )),
        )
        .child(
            button("save-and-leave", labels::SAVE, ButtonKind::Primary, cx)
                .debug_selector(|| "save-and-leave".to_string())
                .on_click(
                    cx.listener(|question, _, window, cx| {
                        question.answer(Answer::Save, window, cx)
                    }),
                ),
        )
}

impl Render for SaveQuestion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SaveQuestion>) -> impl IntoElement {
        let dialog = self
            .asking
            .as_ref()
            .map(|asking| over_the_window("save-question-scrim", question(asking, cx), cx));
        div().absolute().inset_0().children(dialog)
    }
}
