use std::time::Duration;

use gpui::{AnyWindowHandle, AppContext, AsyncApp, Context, Task, WeakEntity, Window};
use gpui_component::Rope;
use tako_protocol::CallError;
use tako_protocol::note::{Note, NoteCreateParams};

use super::disk::look_again;
use super::{Conflict, HeadAndBody, NoteEvent, NoteOnDisk, NoteText, OpenNote, SaveState};
use crate::editor::file_store::{self, CantOpen, CantSave, DiskFile};
use crate::editor::folders::SessionFolders;
use crate::labels::notes as labels;

const AFTER_YOUR_LAST_KEY: Duration = Duration::from_secs(1);
const WHILE_YOU_TYPE: Duration = Duration::from_secs(10);
const MOST_TRIES: usize = 3;

struct ToWrite {
    disk: DiskFile,
    folders: SessionFolders,
    text: String,
    body: Rope,
}

struct ToMake {
    body: Rope,
    making: Task<Result<Note, CallError>>,
}

enum ToSave {
    Make(Box<ToMake>),
    Write(Box<ToWrite>),
}

#[derive(PartialEq, Eq)]
enum Next {
    Done,
    LookAtTheFile,
}

type Opened = (SessionFolders, Result<(DiskFile, String), Box<CantOpen>>);

impl OpenNote {
    pub(super) fn typed(&mut self, cx: &mut Context<OpenNote>) {
        let now = cx.background_executor().now();
        let Some(text) = self.text_mut() else {
            return;
        };
        if !text.has_your_text(cx) {
            text.unsaved_since = None;
            text.save = SaveState::Saved;
            return cx.notify();
        }
        let since = *text.unsaved_since.get_or_insert(now);
        let longest = WHILE_YOU_TYPE.saturating_sub(now.saturating_duration_since(since));
        let wait = match &text.file {
            Some(_) => AFTER_YOUR_LAST_KEY.min(longest),
            None if has_a_whole_line(&text.now(cx).to_string()) => Duration::ZERO,
            None => longest,
        };
        self.saver = cx.spawn(async move |note, cx| {
            cx.background_executor().timer(wait).await;
            note.update(cx, |note, cx| note.save(cx).detach()).ok();
        });
        cx.notify();
    }

    pub fn save(&mut self, cx: &mut Context<OpenNote>) -> Task<()> {
        self.saver = Task::ready(());
        let (turn, window) = (self.turn.clone(), self.window);
        cx.spawn(async move |note, cx| {
            let _turn = turn.lock().await;
            for _ in 0..MOST_TRIES {
                match save_once(&note, window, cx).await {
                    Next::Done => return,
                    Next::LookAtTheFile => look_again(&note, window, cx).await,
                }
            }
        })
    }

    fn what_to_save(&mut self, cx: &mut Context<OpenNote>) -> Option<ToSave> {
        let repo = self.links_of_a_new_note.repo.clone();
        let connection = self.connection.clone();
        let text = self.text_mut()?;
        if text.conflict.is_some() || !text.has_your_text(cx) {
            return None;
        }
        let body = text.now(cx);
        let typed = body.to_string();
        let to_save = match &text.file {
            Some(file) => ToSave::Write(Box::new(ToWrite {
                disk: file.disk.clone(),
                folders: file.folders.clone(),
                text: format!("{}{typed}", file.head),
                body,
            })),
            None if typed.trim().is_empty() => return None,
            None => {
                let params = NoteCreateParams { text: typed, repo };
                let making =
                    connection.update(cx, |connection, cx| connection.create_note(params, cx));
                ToSave::Make(Box::new(ToMake { body, making }))
            }
        };
        text.save = SaveState::Saving;
        cx.notify();
        Some(to_save)
    }

    fn wrote(
        &mut self,
        written: Result<DiskFile, CantSave>,
        body: Rope,
        cx: &mut Context<OpenNote>,
    ) -> Next {
        let Some(text) = self.text_mut() else {
            return Next::Done;
        };
        cx.notify();
        match written {
            Ok(disk) => {
                text.matches(disk, body);
                if text.has_your_text(cx) {
                    self.typed(cx);
                }
                Next::Done
            }
            Err(CantSave::ChangedOnDisk) => Next::LookAtTheFile,
            Err(CantSave::DeletedOnDisk) => {
                text.conflict = Some(Conflict::Deleted);
                Next::Done
            }
            Err(error) => {
                text.save = SaveState::Failed(labels::why_a_save_fails(&error));
                Next::Done
            }
        }
    }

    fn not_made(&mut self, error: &CallError, cx: &mut Context<OpenNote>) {
        if let Some(text) = self.text_mut() {
            text.save = match error {
                CallError::Closed => SaveState::WaitsForTakod,
                error => SaveState::Failed(labels::without_its_code(&error.to_string())),
            };
        }
        cx.notify();
    }

    fn made(&mut self, row: Note, opened: Opened, body: Rope, cx: &mut Context<OpenNote>) -> Next {
        let (folders, opened) = opened;
        self.row = Some(row);
        cx.emit(NoteEvent::Made);
        let Some(text) = self.text_mut() else {
            return Next::Done;
        };
        cx.notify();
        match opened {
            Ok((disk, on_disk)) => {
                let HeadAndBody { head, .. } = HeadAndBody::of(&on_disk, false);
                text.file = Some(NoteOnDisk {
                    disk: disk.clone(),
                    head,
                    folders,
                    looked_at: None,
                });
                text.matches(disk, body);
                self.link_a_new_note(cx);
                if self.text().is_some_and(|text| text.has_your_text(cx)) {
                    self.typed(cx);
                }
            }
            Err(cant_open) => {
                let why = labels::cant_read_it_again(&cant_open);
                text.save = SaveState::Failed(why);
            }
        }
        Next::Done
    }

    pub(super) fn save_it_again(&mut self, _: &mut Window, cx: &mut Context<OpenNote>) {
        self.write_over(None, cx);
    }

    pub(super) fn keep_mine(&mut self, _: &mut Window, cx: &mut Context<OpenNote>) {
        let conflict = self.text().and_then(|text| text.conflict.as_ref());
        if let Some(Conflict::Changed { disk, text }) = conflict {
            let theirs = (disk.as_ref().clone(), text.head.clone());
            self.write_over(Some(theirs), cx);
        }
    }

    fn write_over(&mut self, theirs: Option<(DiskFile, String)>, cx: &mut Context<OpenNote>) {
        let Some(text) = self.text_mut() else {
            return;
        };
        let body = text.now(cx);
        let Some(file) = &mut text.file else {
            return;
        };
        let is_deleted = theirs.is_none();
        if let Some((disk, head)) = theirs {
            file.disk = file.disk.over(&disk);
            file.head = head;
        }
        let (disk, folders) = (file.disk.clone(), file.folders.clone());
        let whole = format!("{}{body}", file.head);
        text.save = SaveState::Saving;
        cx.notify();
        let writing = cx.background_spawn(async move {
            if is_deleted {
                file_store::save_again(&disk, &whole, &folders)
            } else {
                file_store::save(&disk, &whole, &folders)
            }
        });
        let (turn, window) = (self.turn.clone(), self.window);
        cx.spawn(async move |note, cx| {
            let _turn = turn.lock().await;
            let written = writing.await;
            let next = note.update(cx, |note, cx| note.wrote(written, body, cx));
            if next.is_ok_and(|next| next == Next::LookAtTheFile) {
                look_again(&note, window, cx).await;
            }
        })
        .detach();
    }
}

impl NoteText {
    pub(super) fn matches(&mut self, disk: DiskFile, saved: Rope) {
        if let Some(file) = &mut self.file {
            file.disk = disk;
        }
        self.saved = saved;
        self.unsaved_since = None;
        self.save = SaveState::Saved;
        self.conflict = None;
        self.compare = None;
    }
}

fn has_a_whole_line(text: &str) -> bool {
    text.trim_start().contains('\n')
}

async fn save_once(
    note: &WeakEntity<OpenNote>,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Next {
    let to_save = note.update(cx, |note, cx| note.what_to_save(cx));
    match to_save {
        Ok(Some(ToSave::Write(to_write))) => {
            let ToWrite {
                disk,
                folders,
                text,
                body,
            } = *to_write;
            let writing =
                cx.background_spawn(async move { file_store::save(&disk, &text, &folders) });
            let written = writing.await;
            note.update(cx, |note, cx| note.wrote(written, body, cx))
                .unwrap_or(Next::Done)
        }
        Ok(Some(ToSave::Make(to_make))) => {
            let ToMake { body, making } = *to_make;
            let row = match making.await {
                Ok(row) => row,
                Err(error) => {
                    note.update(cx, |note, cx| note.not_made(&error, cx)).ok();
                    return Next::Done;
                }
            };
            let path = row.path.clone();
            let folders = SessionFolders::only(super::notes_folder(&row));
            let opening = cx.background_spawn(async move {
                let opened = file_store::open(&path, &folders);
                (folders, opened)
            });
            let opened = opening.await;
            window
                .update(cx, |_, _, cx| {
                    note.update(cx, |note, cx| note.made(row, opened, body, cx))
                })
                .ok()
                .and_then(Result::ok)
                .unwrap_or(Next::Done)
        }
        Ok(None) | Err(_) => Next::Done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_note_has_a_whole_line_when_its_first_line_ends() {
        assert!(!has_a_whole_line("The staging key"));
        assert!(!has_a_whole_line("\n\nThe staging key"));
        assert!(has_a_whole_line("\nThe staging key\n"));
    }
}
