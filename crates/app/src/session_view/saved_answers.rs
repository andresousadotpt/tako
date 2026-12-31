use std::collections::HashMap;

use gpui::{
    AnyElement, App, Context, Div, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::CallError;
use tako_protocol::note::{Note, NoteId, NoteSaveAnswerParams};
use tako_protocol::types::SessionId;

use super::{SessionView, Target};
use crate::keep_rule::Line;
use crate::labels::Composer;
use crate::labels::notes as texts;
use crate::labels::retro::SAVED;
use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const CHECK: f32 = 12.;

pub struct OpenTheNote(pub NoteId);

impl EventEmitter<OpenTheNote> for SessionView {}

struct SavedAnswer {
    line: Line,
    note: NoteId,
}

#[derive(Default)]
pub(super) struct SavedAnswers {
    saved: HashMap<SessionId, Vec<SavedAnswer>>,
    not_saved: Option<String>,
    saving: Option<Task<()>>,
}

impl SavedAnswers {
    pub(super) fn forget_what_went_wrong(&mut self) {
        self.not_saved = None;
    }

    fn keep(&mut self, session: SessionId, line: Line, note: NoteId) {
        let saved = self.saved.entry(session).or_default();
        saved.retain(|saved| saved.line != line);
        saved.push(SavedAnswer { line, note });
    }

    fn note_under(&self, session: &SessionId, line: &Line) -> Option<&NoteId> {
        let mut saved = self.saved.get(session)?.iter();
        let own = saved.find(|saved| saved.line == *line)?;
        Some(&own.note)
    }
}

impl SessionView {
    pub(super) fn save_the_last_answer(
        &mut self,
        session: SessionId,
        target: Target,
        message: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.composer.update(cx, |composer, cx| {
            let end = message.len();
            composer.set_value(message, window, cx);
            composer.set_selected_range(end..end, cx);
        });
        self.saved_answers.not_saved = None;
        cx.notify();
        let Target::Arm(arm) = target else {
            self.saved_answers.not_saved = Some(texts::NO_ANSWER_YET.to_string());
            return;
        };
        let Some(live) = self.live(cx) else {
            return;
        };
        let info = live.arm_info(&arm);
        if !info.is_some_and(|info| Composer::of(info).can_send()) {
            return;
        }
        let entries = live.arm(&arm).map(|arm| arm.transcript().entries().len());
        let last = entries.unwrap_or_default().saturating_sub(1);
        let line = Line::Entry(arm.clone(), last);
        let params = NoteSaveAnswerParams {
            session: session.clone(),
            arm,
        };
        let saving = self
            .connection
            .update(cx, |connection, cx| connection.save_answer(params, cx));
        self.sending = true;
        self.saved_answers.saving = Some(cx.spawn_in(window, async move |view, cx| {
            let saved = saving.await;
            view.update_in(cx, |view, window, cx| {
                view.answer_saved(session, line, saved, window, cx)
            })
            .ok();
        }));
    }

    fn answer_saved(
        &mut self,
        session: SessionId,
        line: Line,
        saved: Result<Note, CallError>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.sending = false;
        self.composer_keeps_the_focus = false;
        self.sync_unsent(window, cx);
        let is_on_screen = self.session.as_ref() == Some(&session);
        cx.notify();
        match saved {
            Ok(note) => {
                if is_on_screen {
                    self.composer
                        .update(cx, |composer, cx| composer.set_value("", window, cx));
                } else {
                    self.unsent.remove(&session);
                }
                self.saved_answers.keep(session, line.clone(), note.note);
                if is_on_screen {
                    self.remeasure_the_line(&line, cx);
                }
            }
            Err(error) if is_on_screen => {
                self.saved_answers.not_saved = Some(texts::cant_save_the_answer(&error));
            }
            Err(_) => {}
        }
    }

    pub fn saved_answer_under(&self, line: &Line) -> Option<NoteId> {
        let session = self.session.as_ref()?;
        self.saved_answers.note_under(session, line).cloned()
    }

    pub(super) fn answer_not_saved(&self, cx: &App) -> Option<Div> {
        let why = self.saved_answers.not_saved.clone()?;
        Some(
            div()
                .debug_selector(|| "answer-not-saved".to_string())
                .pb(px(4.))
                .text_role(TextRole::Body, cx)
                .text_color(hsla(cx.palette().soon))
                .child(why),
        )
    }
}

pub fn saved_answer(note: NoteId, view: WeakEntity<SessionView>, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let open = button(
        "open-the-saved-note",
        texts::OPEN_IT,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "open-the-saved-note".to_string())
    .on_click(move |_, _, cx| {
        view.update(cx, |_, cx| cx.emit(OpenTheNote(note.clone())))
            .ok();
    });
    div()
        .debug_selector(|| "saved-answer".to_string())
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(40.))
        .pl(px(12.))
        .pr(px(9.))
        .py(px(5.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .child(
            Icon::new(IconName::Check)
                .size(px(CHECK))
                .text_color(hsla(palette.success)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(SAVED),
        )
        .child(open)
        .into_any_element()
}
