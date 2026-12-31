use std::time::Duration;

use gpui::{AnyWindowHandle, AppContext, AsyncApp, Context, WeakEntity, Window};
use gpui_component::Rope;
use gpui_component::input::EditorState;

use super::{Conflict, HeadAndBody, NoteText, OpenNote, Read};
use crate::editor::compare::{Compare, Written};
use crate::editor::disk_edits::DiskEdits;
use crate::editor::disk_look::{DiskText, Look, Seen, look};
use crate::editor::keep_place::{Moved, change_and_keep_the_place};

const BETWEEN_TWO_LOOKS: Duration = Duration::from_secs(1);
pub(super) const LINE_HEIGHT: f32 = 23.;

impl OpenNote {
    pub fn watch(&mut self, cx: &mut Context<OpenNote>) {
        let (turn, window) = (self.turn.clone(), self.window);
        self.watching = cx.spawn(async move |note, cx| {
            loop {
                cx.background_executor().timer(BETWEEN_TWO_LOOKS).await;
                let _turn = turn.lock().await;
                look_again(&note, window, cx).await;
            }
        });
    }

    fn saw(&mut self, look: Look, window: &mut Window, cx: &mut Context<OpenNote>) {
        let Some(text) = self.text_mut() else {
            return;
        };
        if let Some(file) = &mut text.file {
            file.looked_at = look.stamp;
        }
        match look.seen {
            Seen::NothingNew => return,
            Seen::Deleted => {
                text.conflict = Some(Conflict::Deleted);
                text.compare = None;
            }
            Seen::CantEdit(cant_open) if !text.has_your_text(cx) => {
                self.read = Read::CantOpen(cant_open);
            }
            Seen::CantEdit(_) => {
                text.conflict = Some(Conflict::NotText);
                text.compare = None;
            }
            Seen::Text(theirs) => text.saw_text(*theirs, window, cx),
        }
        cx.notify();
    }

    pub(super) fn compare(&mut self, _: &mut Window, cx: &mut Context<OpenNote>) {
        if let Some(text) = self.text_mut() {
            text.compare = text.compare_with_theirs(cx);
        }
        cx.notify();
    }

    pub(super) fn back_to_your_text(&mut self, _: &mut Window, cx: &mut Context<OpenNote>) {
        if let Some(text) = self.text_mut() {
            text.compare = None;
        }
        cx.notify();
    }

    pub(super) fn take_theirs(&mut self, window: &mut Window, cx: &mut Context<OpenNote>) {
        let Some(own) = self.text_mut() else {
            return;
        };
        if let Some(Conflict::Changed { disk, text }) = own.conflict.take() {
            own.take(*disk, &text, window, cx);
        }
        cx.notify();
    }

    pub(super) fn close_the_deleted_note(&mut self, _: &mut Window, cx: &mut Context<OpenNote>) {
        self.close(cx);
    }
}

impl NoteText {
    fn saw_text(&mut self, theirs: DiskText, window: &mut Window, cx: &mut Context<OpenNote>) {
        let Some(file) = &mut self.file else {
            return;
        };
        if theirs.disk.has_the_bytes_of(&file.disk) {
            self.conflict = None;
            self.compare = None;
            return;
        }
        let split = HeadAndBody::of(&theirs.text, self.is_the_whole_file);
        let now = self.state.read(cx).text().clone();
        if now == split.body.as_str() {
            file.head = split.head;
            return self.matches(theirs.disk, now);
        }
        if now == self.saved {
            return self.take(theirs.disk, &split, window, cx);
        }
        let only_its_fields_changed = self.saved == split.body.as_str();
        if only_its_fields_changed {
            file.head = split.head;
            file.disk = theirs.disk;
            self.conflict = None;
            return;
        }
        let is_shown_already = matches!(
            &self.conflict,
            Some(Conflict::Changed { disk, .. }) if disk.has_the_bytes_of(&theirs.disk)
        );
        if !is_shown_already {
            self.conflict = Some(Conflict::Changed {
                disk: Box::new(theirs.disk),
                text: split,
            });
            if self.compare.is_some() {
                self.compare = self.compare_with_theirs(cx);
            }
        }
    }

    fn take(
        &mut self,
        disk: crate::editor::file_store::DiskFile,
        theirs: &HeadAndBody,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) {
        let edits = DiskEdits::between(&self.now(cx).to_string(), &theirs.body);
        if let Some((old, new)) = edits.as_one_edit() {
            let moved = Moved {
                offset: |offset| edits.moved_offset(offset),
                line: |line| edits.moved_line(line),
            };
            let put_in =
                |state: &mut EditorState, window: &mut Window, cx: &mut Context<EditorState>| {
                    state.set_selected_range(old, cx);
                    state.replace(theirs.body[new].to_string(), window, cx);
                };
            change_and_keep_the_place(&self.state, &moved, put_in, LINE_HEIGHT, window, cx);
        }
        if let Some(file) = &mut self.file {
            file.head.clone_from(&theirs.head);
        }
        self.matches(disk, Rope::from(theirs.body.as_str()));
    }

    fn compare_with_theirs(&self, cx: &mut Context<OpenNote>) -> Option<Compare> {
        let Some(Conflict::Changed { text, .. }) = &self.conflict else {
            return None;
        };
        let yours = self.now(cx).to_string();
        Some(Compare::new(&text.body, &yours, Written::Prose, cx))
    }
}

pub(super) async fn look_again(
    note: &WeakEntity<OpenNote>,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) {
    let to_look = note.read_with(cx, |note, cx| {
        let text = note.text()?;
        let file = text.file.as_ref()?;
        let last = file.looked_at;
        Some((file.disk.clone(), last, file.folders.clone(), text.now(cx)))
    });
    let Ok(Some((disk, last, folders, now))) = to_look else {
        return;
    };
    let looking = cx.background_spawn(async move { look(&disk, last, &folders, &now) });
    let looked = looking.await;
    window
        .update(cx, |_, window, cx| {
            note.update(cx, |note, cx| note.saw(looked, window, cx))
                .ok()
        })
        .ok();
}
