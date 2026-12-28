use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use futures::lock::Mutex;
use gpui::{App, AppContext, AsyncWindowContext, Context, WeakEntity, Window};
use gpui_component::Rope;
use tako_protocol::arm::ArmId;
use tako_protocol::session::SessionArm;
use tako_protocol::types::SessionId;

use super::put_in_one_step;
use crate::editor::edit_sets::OneEdit;
use crate::editor::edit_sets::changes::{FileChange, OpenText};
use crate::editor::edit_sets::disk_steps::{DiskStep, OnDisk, Stopped, put_back, run_all};
use crate::editor::file_store::CantSave;
use crate::editor::keep_place::Moved;
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::EditorView;
use crate::editor::your_lines::new_lines;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Apply,
    Undo,
}

#[derive(Debug)]
pub enum NotChanged {
    TextChanged(PathBuf),
    AnArmWorks,
    Stopped(Stopped),
    TheEditorIsGone,
}

pub struct Change {
    pub asked_in: FileKey,
    pub files: Vec<FileChange>,
    pub direction: Direction,
}

pub async fn change_files(
    view: &WeakEntity<EditorView>,
    change: Change,
    cx: &mut AsyncWindowContext,
) -> Result<Vec<FileChange>, NotChanged> {
    let is_gone = |_| NotChanged::TheEditorIsGone;
    let session = change.asked_in.session.clone();
    let turns = view.update(cx, |view, _| view.turns_of(&session, &change.files));
    let mut its_our_turn = Vec::new();
    for turn in turns.map_err(is_gone)? {
        its_our_turn.push(turn.lock_owned().await);
    }
    let folders = view.update(cx, |view, cx| {
        view.can_change(&change, cx)?;
        Ok::<_, NotChanged>(view.folders(&session, cx))
    });
    let folders = folders.map_err(is_gone)??;
    let (steps, folders_of_the_steps) = (steps_of(&change.files), folders.clone());
    let running = cx.background_spawn(async move { run_all(steps, &folders_of_the_steps) });
    let done = running.await.map_err(NotChanged::from)?;
    let mut files = change.files.clone();
    take_steps(&mut files, done.clone());
    let put_in = view.update_in(cx, |view, window, cx| {
        view.has_the_texts_before(&change, cx)?;
        for file in &files {
            view.change_the_open_text(&session, file, window, cx);
        }
        Ok(())
    });
    let Err(why) = put_in.map_err(is_gone).flatten() else {
        return Ok(files);
    };
    let putting_back = cx.background_spawn(async move { put_back(done, &folders) });
    let still_changed = putting_back.await;
    match still_changed.first() {
        Some(path) => Err(NotChanged::Stopped(Stopped {
            path: path.clone(),
            error: CantSave::ChangedOnDisk,
            still_changed,
        })),
        None => Err(why),
    }
}

impl From<Stopped> for NotChanged {
    fn from(stopped: Stopped) -> NotChanged {
        let changed = matches!(
            stopped.error,
            CantSave::ChangedOnDisk | CantSave::DeletedOnDisk
        );
        if changed && stopped.still_changed.is_empty() {
            NotChanged::TextChanged(stopped.path)
        } else {
            NotChanged::Stopped(stopped)
        }
    }
}

fn steps_of(files: &[FileChange]) -> Vec<DiskStep> {
    let steps = files.iter().flat_map(|file| &file.steps);
    steps.cloned().collect()
}

fn take_steps(files: &mut [FileChange], done: Vec<DiskStep>) {
    let steps = files.iter_mut().flat_map(|file| &mut file.steps);
    for (step, done) in steps.zip(done) {
        *step = done;
    }
}

fn new_on_disk(file: &FileChange) -> Option<&OnDisk> {
    file.steps.iter().find_map(|step| match step {
        DiskStep::Write { new, .. } => Some(&**new),
        DiskStep::Create(new) => Some(new),
        DiskStep::Remove(_) => None,
    })
}

impl EditorView {
    pub(super) fn open_texts(&self, session: &SessionId, cx: &App) -> HashMap<PathBuf, OpenText> {
        let texts = self.files.of_session(session).map(|file| {
            let text = OpenText {
                now: file.now(cx),
                saved: file.saved().clone(),
                disk: file.disk.clone(),
                version: self.version_in_takod(file),
                is_unsaved: file.is_unsaved(),
            };
            (file.key.path.clone(), text)
        });
        texts.collect()
    }

    pub(super) fn arm_at_work(&self, file: &FileKey, cx: &App) -> Option<ArmId> {
        let folder = &self.files.get(file)?.disk.place.as_ref()?.folder.path;
        let sessions = self.connection.read(cx).live_sessions();
        let arms = &sessions.session(&file.session)?.info().arms;
        let at_work = |arm: &&SessionArm| arm.in_turn && arm.works_in(folder);
        arms.iter().find(at_work).map(|arm| arm.arm.clone())
    }

    fn turns_of(&self, session: &SessionId, files: &[FileChange]) -> Vec<Arc<Mutex<()>>> {
        let mut open: Vec<&OpenFile> = files
            .iter()
            .filter_map(|file| self.open_file_of(session, file))
            .collect();
        open.sort_by(|one, other| one.key.path.cmp(&other.key.path));
        open.into_iter().map(|file| file.turn.clone()).collect()
    }

    fn open_file_of(&self, session: &SessionId, file: &FileChange) -> Option<&OpenFile> {
        self.files.get(&FileKey {
            session: session.clone(),
            path: file.old_path.clone()?,
        })
    }

    fn can_change(&self, change: &Change, cx: &App) -> Result<(), NotChanged> {
        if change.direction == Direction::Apply && self.arm_at_work(&change.asked_in, cx).is_some()
        {
            return Err(NotChanged::AnArmWorks);
        }
        self.has_the_texts_before(change, cx)
    }

    fn has_the_texts_before(&self, change: &Change, cx: &App) -> Result<(), NotChanged> {
        let session = &change.asked_in.session;
        let changed = change.files.iter().find(|file| {
            let was_unsaved = file.stays_unsaved;
            match self.open_file_of(session, file) {
                None => was_unsaved && change.direction == Direction::Apply,
                Some(open) => {
                    let is_as_before = open.is_unsaved() == was_unsaved
                        || (change.direction == Direction::Undo && was_unsaved);
                    !is_as_before || open.now(cx) != file.before
                }
            }
        });
        match changed {
            Some(file) => Err(NotChanged::TextChanged(file.some_path().to_path_buf())),
            None => Ok(()),
        }
    }

    fn change_the_open_text(
        &mut self,
        session: &SessionId,
        change: &FileChange,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(old) = self.open_file_of(session, change) else {
            return;
        };
        let old = old.key.clone();
        match &change.path {
            None => self.discard(std::slice::from_ref(&old)),
            Some(path) if *path == old.path => self.put_the_change_in(&old, change, window, cx),
            Some(_) => self.move_the_open_file(&old, change, window, cx),
        }
    }

    fn put_the_change_in(
        &mut self,
        key: &FileKey,
        change: &FileChange,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if let Some(edit) = &change.edit {
            self.put_the_edit_in(key, edit, [&change.before, &change.after], window, cx);
        }
        let at = self.moment(key, cx);
        let (Some(new), Some(file)) = (new_on_disk(change), self.files.get_mut(key)) else {
            return;
        };
        let now = file.now(cx);
        file.matches(new.file.clone(), new.text.clone(), at, &now);
        self.text_saved(key);
    }

    fn move_the_open_file(
        &mut self,
        old: &FileKey,
        change: &FileChange,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let (Some(new), Some(file)) = (new_on_disk(change), self.files.remove(old)) else {
            return;
        };
        let at = self.moment(old, cx);
        let (disk, saved) = (new.file.clone(), new.text.to_string());
        let folders = file.folders.clone();
        let mut moved = OpenFile::new(old.session.clone(), disk, saved, folders, at, window, cx);
        let caret = file.text.read(cx).cursor();
        let caret = change
            .edit
            .as_ref()
            .map_or(caret, |edit| edit.moved_offset(caret));
        moved.text.update(cx, |state, cx| {
            if change.after != new.text {
                state.replace_all(change.after.to_string(), window, cx);
            }
            state.set_selected_range(caret..caret, cx);
        });
        moved.compare_with_saved(&change.after);
        let new = moved.key.clone();
        self.files.put(moved);
        self.follow_the_moved_file(old, &new);
    }

    pub(super) fn put_the_edit_in(
        &mut self,
        file: &FileKey,
        edit: &OneEdit,
        [before, after]: [&Rope; 2],
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let moved = Moved {
            offset: |offset| edit.moved_offset(offset),
            line: |line| edit.moved_line(line, before, after),
        };
        if let Some(file) = self.files.get_mut(file) {
            file.tako_put_in.extend(new_lines(before, after));
            put_in_one_step(&file.text, edit, &moved, window, cx);
        }
    }
}
