use gpui::{Context, Window};
use tako_protocol::CallError;
use tako_protocol::code;
use tako_protocol::loop_change::{
    LoopChange, LoopChangeParams, LoopEdit, LoopReadParams, LoopText,
};
use tako_protocol::loop_file::LoopFileContent;

use super::mistake::mistake_in;
use super::{AFTER_YOU_TYPE, LeftOut, LoopCanvas, Shown, changes, file_panel, labels};

impl LoopCanvas {
    pub(super) fn read(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        if self.saving.is_some() || !self.is_open {
            return;
        }
        let params = LoopReadParams {
            name: self.name.clone(),
            place: self.place.clone(),
        };
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.read_loop(params, cx));
        self.reading = cx.spawn_in(window, async move |canvas, cx| {
            let read = reading.await;
            canvas
                .update_in(cx, |canvas, window, cx| canvas.was_read(read, window, cx))
                .ok();
        });
    }

    pub(super) fn was_read(
        &mut self,
        read: Result<LoopText, CallError>,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        match read {
            Ok(_) if self.saving.is_some() => {}
            Ok(text) => {
                self.cant_read = None;
                let is_new = self.text.as_ref().map(|own| &own.hash) != Some(&text.hash);
                if is_new {
                    self.moved = None;
                }
                match self.unsaved_text(cx).filter(|_| is_new) {
                    Some(typed) => self.leave_out_your_text(typed, text, window, cx),
                    None => self.take(text, window, cx),
                }
            }
            Err(CallError::Closed) => {}
            Err(error) => self.cant_read = Some(labels::cant_read(&error)),
        }
        cx.notify();
    }

    pub(super) fn leave_out_your_text(
        &mut self,
        typed: String,
        now: LoopText,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.left_out = Some(LeftOut {
            edit: LoopEdit::Text { text: typed },
            before: None,
        });
        file_panel::show_text(&self.file, &now.text, window, cx);
        self.take(now, window, cx);
    }

    pub(super) fn take(
        &mut self,
        text: LoopText,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let has_your_text = self.unsaved_text(cx).is_some();
        if !has_your_text {
            file_panel::show_text(&self.file, &text.text, window, cx);
        }
        self.text = Some(text);
        self.look_for_a_mistake(cx);
        self.forget_what_is_gone(window, cx);
        self.light_up(cx);
    }

    pub(super) fn look_for_a_mistake(&mut self, cx: &mut Context<LoopCanvas>) {
        let Some(text) = &self.text else {
            return;
        };
        self.mistake = mistake_in(text, &self.place, &self.arms);
        match &text.content {
            LoopFileContent::Loop(fields)
                if self.mistake.is_none() || self.shown.fields.is_none() =>
            {
                self.shown = Shown {
                    fields: Some(fields.clone()),
                    is_the_file: true,
                };
            }
            LoopFileContent::Loop(fields) => {
                self.shown.is_the_file = self.shown.fields.as_ref() == Some(fields);
            }
            LoopFileContent::Error(_) => self.shown.is_the_file = false,
        }
        self.light_up(cx);
    }

    pub(super) fn change(
        &mut self,
        change: LoopChange,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        if self.can_change(cx) {
            self.send(LoopEdit::Change { change }, window, cx);
        }
    }

    pub(super) fn send(
        &mut self,
        edit: LoopEdit,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.refused = None;
        self.left_out = None;
        self.moved = None;
        self.waiting.push_back(edit);
        if self.saving.is_none() {
            self.save_the_next(window, cx);
        }
        self.forget_what_is_gone(window, cx);
        cx.notify();
    }

    pub(super) fn save_the_next(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        self.saving = None;
        let (Some(edit), Some(text)) = (self.waiting.front().cloned(), &self.text) else {
            return;
        };
        let params = LoopChangeParams {
            name: self.name.clone(),
            place: self.place.clone(),
            hash: text.hash.clone(),
            edit,
        };
        let saving = self
            .connection
            .update(cx, |connection, cx| connection.change_loop(params, cx));
        self.saving = Some(cx.spawn_in(window, async move |canvas, cx| {
            let saved = saving.await;
            canvas
                .update_in(cx, |canvas, window, cx| canvas.was_saved(saved, window, cx))
                .ok();
        }));
    }

    pub(super) fn was_saved(
        &mut self,
        saved: Result<LoopText, CallError>,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let Some(edit) = self.waiting.pop_front() else {
            return;
        };
        let is_the_undo = self.undo.take_if(|undo| *undo == edit).is_some();
        match saved {
            Ok(text) => {
                self.remember_the_text_before(&edit);
                self.take(text, window, cx);
                self.save_the_next(window, cx);
            }
            Err(CallError::Rpc(error)) if error.code == code::LOOP_CHANGED && !is_the_undo => {
                self.left_out = Some(LeftOut {
                    edit,
                    before: self.shown.fields.clone(),
                });
                self.start_over(window, cx);
            }
            Err(error) => {
                self.refused = Some(labels::cant_change(&error));
                self.start_over(window, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn start_over(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        self.waiting.clear();
        self.saving = None;
        self.words = None;
        self.moved = None;
        let is_your_text = matches!(
            &self.left_out,
            Some(LeftOut {
                edit: LoopEdit::Text { .. },
                ..
            })
        );
        if let Some(text) = self.text.as_ref().filter(|_| is_your_text) {
            file_panel::show_text(&self.file, &text.text, window, cx);
        }
        self.forget_what_is_gone(window, cx);
        self.read(window, cx);
    }

    pub(super) fn do_it_again(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let Some(left_out) = self.left_out.take() else {
            return;
        };
        match (&left_out.edit, self.can_be_done_again(&left_out)) {
            (LoopEdit::Text { text }, _) => {
                file_panel::show_text(&self.file, text, window, cx);
                self.save_the_text(window, cx);
            }
            (edit, true) if self.can_change(cx) => self.send(edit.clone(), window, cx),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn can_be_done_again(&self, left_out: &LeftOut) -> bool {
        match &left_out.edit {
            LoopEdit::Text { .. } => true,
            edit => {
                let now = self.shown.fields.as_ref();
                let both = left_out.before.as_ref().zip(now);
                self.shown.is_the_file
                    && both
                        .is_some_and(|(before, now)| changes::can_be_done_again(edit, before, now))
            }
        }
    }

    pub(super) fn unsaved_text(&self, cx: &Context<LoopCanvas>) -> Option<String> {
        let saved = self.text.as_ref()?;
        let typed = self.file.read(cx).value();
        (typed.as_ref() != saved.text).then(|| typed.to_string())
    }

    pub(super) fn typed(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        if self.unsaved_text(cx).is_none() {
            return;
        }
        self.typing = cx.spawn_in(window, async move |canvas, cx| {
            cx.background_executor().timer(AFTER_YOU_TYPE).await;
            canvas
                .update_in(cx, |canvas, window, cx| canvas.save_the_text(window, cx))
                .ok();
        });
        cx.notify();
    }

    pub(super) fn save_the_text(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        if self.is_shipped() {
            return;
        }
        if let Some(text) = self.unsaved_text(cx) {
            let edit = LoopEdit::Text { text };
            if self.waiting.back() != Some(&edit) {
                self.send(edit, window, cx);
            }
        }
    }
}
