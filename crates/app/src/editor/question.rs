use gpui::prelude::FluentBuilder;
use gpui::{
    Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div,
};
use tako_app::terminal::TerminalKey;
use tako_protocol::types::SessionId;

use crate::editor::labels;
use crate::editor::menu::NewTerminalHere;
use crate::editor::open_files::{FileKey, UnsavedFile};
use crate::focus::stays_inside;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::{dialog_box, dialog_rows, over_the_window, title_line};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 460.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leaving {
    Editor,
    EditorForATerminal(NewTerminalHere),
    EditorForAnArm(TerminalKey),
    Window,
    App,
    AppAndArms,
    Session(SessionId),
    ScratchFolder(SessionId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Save,
    DontSave,
}

impl Leaving {
    pub fn closes_your_notes(&self) -> bool {
        matches!(self, Leaving::Window | Leaving::App | Leaving::AppAndArms)
    }
}

#[derive(Default)]
pub struct Unsaved {
    pub files: Vec<UnsavedFile>,
    pub notes: Vec<String>,
}

impl Unsaved {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.notes.is_empty()
    }
}

pub struct Answered {
    pub leaving: Leaving,
    pub files: Vec<FileKey>,
    pub answer: Answer,
}

struct Asking {
    leaving: Leaving,
    unsaved: Unsaved,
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
        let unsaved = self.asking.iter().map(|asking| &asking.unsaved);
        unsaved
            .flat_map(|unsaved| {
                let files = unsaved.files.iter().map(|file| file.path.to_string());
                files.chain(unsaved.notes.iter().cloned())
            })
            .collect()
    }

    pub fn ask(
        &mut self,
        leaving: Leaving,
        unsaved: Unsaved,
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
            unsaved,
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn has_focus_on_no_button(&self, window: &Window) -> bool {
        let asking = self.asking.as_ref();
        asking.is_some_and(|asking| asking.focus.is_focused(window))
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
                files: asking
                    .unsaved
                    .files
                    .into_iter()
                    .map(|file| file.key)
                    .collect(),
                answer,
            });
        }
    }
}

fn question(asking: &Asking, cx: &Context<SaveQuestion>) -> impl IntoElement {
    let title = labels::save_your_text(asking.unsaved.files.len() + asking.unsaved.notes.len());
    dialog_box("save-question", WIDTH, cx)
        .child(title_line(cx).child(title))
        .track_focus(&asking.focus)
        .map(|card| stays_inside(card, &asking.focus))
        .on_key_down(cx.listener(|question, event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "escape" => {
                    question.close(window, cx);
                }
                "enter" if question.has_focus_on_no_button(window) => {
                    question.answer(Answer::Save, window, cx)
                }
                _ => {}
            }
        }))
        .child(labels::YOU_LOSE_WHAT_YOU_TYPED)
        .child(files(&asking.unsaved, cx))
        .child(buttons(cx))
}

fn files(unsaved: &Unsaved, cx: &Context<SaveQuestion>) -> impl IntoElement {
    let of_repos = unsaved.files.iter().map(|file| {
        let badge = badge_unless_scratch(&file.badge, BadgeSize::Medium, cx);
        (badge, file.path.clone())
    });
    let notes = unsaved.notes.iter().map(|note| (None, note.into()));
    let rows = of_repos.chain(notes).map(|(badge, path)| {
        div()
            .text_role(TextRole::Mono, cx)
            .text_color(hsla(cx.palette().text))
            .children(badge)
            .child(div().min_w_0().truncate().child(path))
    });
    dialog_rows("unsaved-files", rows, cx)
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
