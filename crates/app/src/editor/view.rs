use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use futures::future::join_all;
use gpui::{
    Action, AnyWindowHandle, App, AppContext, Bounds, Context, Div, Entity, EventEmitter,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, px,
};
use gpui_component::input::{
    Editor, Enter, Escape, GutterStyle, IndentInline, MoveDown, MoveUp, Redo, Undo,
};
use gpui_component::{Rope, Theme};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::language_server::{FilePlace, TextPlace};
use tako_protocol::learner::{LearnerReadParams, LearnerWroteParams};
use tako_protocol::types::SessionId;

use crate::actions::{
    Fold, Format, GoBackAFile, NextProblem, OrganizeImports, PreviousProblem, Rename, SaveFile,
    ShowCalls, ShowCompletion, ShowProblems, ShowQuickFixes, ShowSignature, ShowSymbols,
    UndoRename, Unfold,
};
use crate::connection::Connection;
use crate::editor::cant_open::cant_open;
use crate::editor::file_store::{self, CantOpen, CantSave, DiskFile};
use crate::editor::folders::{Place, SessionFolders};
use crate::editor::folding;
use crate::editor::ghost_prediction::GhostPredictions;
use crate::editor::head::{Head, Pill, head};
use crate::editor::labels;
use crate::editor::language_server::LanguageTools;
use crate::editor::language_server::go_to::place_actions;
use crate::editor::language_server::places::{offset_of, position_of};
use crate::editor::language_server::problems::{Neighbor, ProblemTarget};
use crate::editor::menu::OpenMenu;
use crate::editor::on_disk::look_again;
use crate::editor::open_files::{FileKey, OpenFile, OpenFiles, UnsavedFile, YourText, shown_path};
use crate::editor::symbols::OpenTree;
use crate::editor::system_settings::open_system_settings;
use crate::editor::your_lines::YourLines;
use crate::parts::banner::{Banner, Tone, banner};
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::status_line::{StatusNote, status_line};
use crate::reading_time::{FileText, OnScreen, ReadingTime, ShowsFiles, count_while_drawn};
use crate::session_view::AskAnAgent;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const KEY_CONTEXT: &str = "FileEditor";
pub(in crate::editor) const ROW_HEIGHT: f32 = 22.;
const GAP_AFTER_THE_LINE_NUMBER: f32 = 14.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenInEditor {
    pub path: PathBuf,
    pub at: Option<TextPlace>,
}

impl OpenInEditor {
    pub fn at_line(path: PathBuf, line: u32) -> OpenInEditor {
        let at = TextPlace {
            line: line.saturating_sub(1),
            column: 0,
        };
        OpenInEditor { path, at: Some(at) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Shown {
    File(FileKey),
    CantOpen(Box<CantOpen>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Forward,
    Back,
}

struct Opening {
    number: u64,
    session: SessionId,
    folders: SessionFolders,
    target: Target,
    direction: Direction,
}

#[derive(Default)]
pub(super) struct Target {
    pub at: Option<TextPlace>,
    pub kind: TargetKind,
}

#[derive(Default)]
pub(super) enum TargetKind {
    #[default]
    Place,
    Name {
        bytes: usize,
    },
    Problem(Box<ProblemTarget>),
}

pub(super) struct Failure<'a> {
    pub path: &'a Path,
    pub place: Option<&'a Place>,
    pub message: SharedString,
}

struct Writing {
    disk: DiskFile,
    folders: SessionFolders,
    text: Rope,
    is_deleted: bool,
    yours: YourLines,
}

pub struct EditorView {
    pub(super) connection: Entity<Connection>,
    pub(super) window: AnyWindowHandle,
    pub(super) watching: Option<Task<()>>,
    pub(super) files: OpenFiles,
    session: Option<SessionId>,
    shown: BTreeMap<SessionId, Shown>,
    before: BTreeMap<SessionId, Vec<PathBuf>>,
    openings: u64,
    is_expanded: bool,
    has_the_whole_area: bool,
    is_behind_the_thread: bool,
    ask_error: Option<(PathBuf, String)>,
    pub(super) menu: Option<OpenMenu>,
    pub(super) language: LanguageTools,
    pub(super) ghost: GhostPredictions,
    pub(super) symbol_tree: Option<OpenTree>,
    pub(super) symbols_row: Rc<Cell<Bounds<Pixels>>>,
    reading_time: ReadingTime,
    _window_activation: Subscription,
    _takod: [Subscription; 3],
    _theme: Subscription,
}

struct SavedText {
    disk: DiskFile,
    lines_you_wrote: u32,
}

impl Writing {
    fn save(self) -> Result<SavedText, CantSave> {
        let text = self.text.to_string();
        let disk = if self.is_deleted {
            file_store::save_again(&self.disk, &text, &self.folders)
        } else {
            file_store::save(&self.disk, &text, &self.folders)
        }?;
        Ok(SavedText {
            disk,
            lines_you_wrote: self.yours.count(),
        })
    }
}

impl EventEmitter<AskAnAgent> for EditorView {}

pub struct CameToTheFront;

impl EventEmitter<CameToTheFront> for EditorView {}

impl EditorView {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) -> EditorView {
        let window_activation = cx.observe_window_activation(window, |view, window, cx| {
            if window.is_window_active() {
                view.watch(cx);
            }
        });
        let takod = EditorView::link_to_takod(&connection, cx);
        EditorView {
            connection,
            window: window.window_handle(),
            watching: None,
            files: OpenFiles::default(),
            session: None,
            shown: BTreeMap::new(),
            before: BTreeMap::new(),
            openings: 0,
            is_expanded: false,
            has_the_whole_area: false,
            is_behind_the_thread: false,
            ask_error: None,
            menu: None,
            language: LanguageTools::default(),
            ghost: GhostPredictions::default(),
            symbol_tree: None,
            symbols_row: Rc::default(),
            reading_time: ReadingTime::default(),
            _window_activation: window_activation,
            _takod: takod,
            _theme: cx.observe_global::<Theme>(|view, cx| {
                view.unlight_every_symbol(cx);
                view.color_the_signature(cx);
            }),
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<EditorView>) {
        if self.session == session {
            return;
        }
        self.session = session;
        self.openings += 1;
        self.is_expanded = false;
        self.is_behind_the_thread = true;
        self.menu = None;
        self.watch(cx);
        cx.notify();
    }

    pub fn is_open(&self) -> bool {
        match self.shown_now() {
            Some(Shown::File(key)) => self.files.get(key).is_some(),
            Some(Shown::CantOpen(_)) => true,
            None => false,
        }
    }

    pub fn is_expanded(&self) -> bool {
        self.is_expanded || self.shown_preview().is_some()
    }

    pub(super) fn has_the_whole_area(&self) -> bool {
        self.has_the_whole_area
    }

    pub fn is_behind_the_thread(&self) -> bool {
        self.is_behind_the_thread
    }

    pub fn go_behind_the_thread(&mut self, cx: &mut Context<EditorView>) {
        self.is_behind_the_thread = true;
        self.menu = None;
        self.symbol_tree = None;
        cx.notify();
    }

    pub fn make_room_for_the_thread(&mut self, cx: &mut Context<EditorView>) {
        self.is_expanded = false;
        self.go_behind_the_thread(cx);
    }

    pub fn come_to_the_front(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        self.is_behind_the_thread = false;
        self.focus_the_text(window, cx);
        cx.emit(CameToTheFront);
        cx.notify();
    }

    pub fn give_the_whole_area(&mut self, whole: bool) {
        self.has_the_whole_area = whole;
    }

    pub fn shown_file(&self) -> Option<&OpenFile> {
        match self.shown_now()? {
            Shown::File(key) => self.files.get(key),
            Shown::CantOpen(_) => None,
        }
    }

    pub fn shows(&self, file: &FileKey) -> bool {
        matches!(self.shown_now(), Some(Shown::File(shown)) if shown == file)
    }

    pub(super) fn is_shown_in_its_session(&self, file: &FileKey) -> bool {
        self.shown.get(&file.session) == Some(&Shown::File(file.clone()))
    }

    pub(super) fn shown_file_mut(&mut self) -> Option<&mut OpenFile> {
        let key = self.shown_file()?.key.clone();
        self.files.get_mut(&key)
    }

    pub fn unsaved_texts(&self, session: &SessionId, cx: &App) -> Vec<YourText> {
        self.files
            .unsaved()
            .filter(|file| &file.key.session == session)
            .map(|file| YourText {
                real_path: file.key.path.clone(),
                text: file.text.read(cx).text().clone(),
            })
            .collect()
    }

    pub fn unsaved_files(&self) -> Vec<UnsavedFile> {
        self.files.unsaved().map(OpenFile::as_unsaved).collect()
    }

    #[cfg(test)]
    pub fn fail_the_save(&mut self, error: CantSave, cx: &mut Context<EditorView>) {
        let shown = self.shown_file().map(|file| file.key.clone());
        if let Some(file) = shown.and_then(|key| self.files.get_mut(&key)) {
            file.save_error = Some(error);
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn fail_the_open(&mut self, reason: file_store::WhyNot, cx: &mut Context<EditorView>) {
        let session = self.session.clone();
        if let Some(Shown::CantOpen(file)) =
            session.and_then(|session| self.shown.get_mut(&session))
        {
            file.reason = reason;
            file.size = None;
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn kept_files(&self) -> Vec<PathBuf> {
        self.files.paths()
    }

    #[cfg(test)]
    pub fn kept_texts(&self, session: &SessionId, cx: &App) -> Vec<(PathBuf, String)> {
        let files = self.files.of_session(session);
        let texts = files.map(|file| (file.key.path.clone(), file.now(cx).to_string()));
        texts.collect()
    }

    pub fn open(&mut self, file: OpenInEditor, window: &Window, cx: &mut Context<EditorView>) {
        let target = Target {
            at: file.at,
            kind: TargetKind::Place,
        };
        self.open_file(&file.path, target, Direction::Forward, window, cx);
    }

    pub(super) fn open_place(
        &mut self,
        place: &FilePlace,
        window: &Window,
        cx: &mut Context<EditorView>,
    ) {
        let target = Target {
            at: Some(place.at),
            kind: TargetKind::Place,
        };
        self.open_file(&place.path, target, Direction::Forward, window, cx);
    }

    pub(super) fn open_and_light_place(
        &mut self,
        place: &FilePlace,
        window: &Window,
        cx: &mut Context<EditorView>,
    ) {
        let target = Target {
            at: Some(place.at),
            kind: TargetKind::Name {
                bytes: (place.name.end - place.name.start) as usize,
            },
        };
        self.open_file(&place.path, target, Direction::Forward, window, cx);
    }

    pub(super) fn open_or_stay(
        &mut self,
        path: &Path,
        target: Target,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let is_shown = self.shown_file().is_some_and(|file| file.key.path == path);
        if !is_shown {
            self.open_file(path, target, Direction::Forward, window, cx);
            return;
        }
        self.openings += 1;
        self.menu = None;
        self.go_to_the_target(target, window, cx);
        self.focus_the_text(window, cx);
    }

    fn go_to_the_target(
        &mut self,
        target: Target,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.unlight_the_name(cx);
        let (Some(at), Some(file)) = (target.at, self.shown_file()) else {
            return;
        };
        let start = file.text.clone().update(cx, |text, cx| {
            let position = position_of(text.text(), at);
            text.unfold_at(position, cx);
            text.set_cursor_position(position, window, cx);
            offset_of(text.text(), at)
        });
        match target.kind {
            TargetKind::Place => {}
            TargetKind::Name { bytes } if bytes > 0 => {
                self.light_the_name(start..start + bytes, cx);
            }
            TargetKind::Name { .. } => {}
            TargetKind::Problem(problem) => self.arrived_at_a_problem(*problem, window, cx),
        }
    }

    fn open_file(
        &mut self,
        path: &Path,
        target: Target,
        direction: Direction,
        window: &Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.openings += 1;
        let opening = Opening {
            number: self.openings,
            folders: self.folders(&session, cx),
            session,
            target,
            direction,
        };
        let (path, folders) = (path.to_path_buf(), opening.folders.clone());
        let reading = cx.background_spawn(async move { file_store::open(&path, &folders) });
        cx.spawn_in(window, async move |view, cx| {
            let read = reading.await;
            view.update_in(cx, |view, window, cx| {
                view.opened(opening, read, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn opened(
        &mut self,
        opening: Opening,
        read: Result<(DiskFile, String), Box<CantOpen>>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if opening.number != self.openings {
            return;
        }
        let shown = match read {
            Ok((disk, text)) => {
                let key = FileKey {
                    session: opening.session.clone(),
                    path: disk.path.clone(),
                };
                let can_stay = self
                    .files
                    .get(&key)
                    .is_some_and(|file| file.is_unsaved() || file.disk.has_the_text_of(&disk));
                if can_stay {
                    self.files.use_again(&key);
                } else {
                    let session = opening.session.clone();
                    let now = self.moment(&key, cx);
                    let file = OpenFile::new(session, disk, text, opening.folders, now, window, cx);
                    self.files.put(file);
                }
                Shown::File(key)
            }
            Err(cant_open) => {
                let unsaved = self.files.unsaved_at(&opening.session, &cant_open.path);
                unsaved.map_or(Shown::CantOpen(cant_open), Shown::File)
            }
        };
        self.change_to(opening.session, shown, opening.direction);
        self.menu = None;
        self.go_to_the_target(opening.target, window, cx);
        self.come_to_the_front(window, cx);
        self.watch(cx);
    }

    fn change_to(&mut self, session: SessionId, shown: Shown, direction: Direction) {
        let left = self.shown.insert(session.clone(), shown.clone());
        let Some(Shown::File(left)) = left else {
            return;
        };
        if direction == Direction::Forward && Shown::File(left.clone()) != shown {
            self.before.entry(session).or_default().push(left.path);
        }
    }

    pub(super) fn show_instead(&mut self, key: &FileKey, shown: Shown) {
        if self.shown.get(&key.session) == Some(&Shown::File(key.clone())) {
            self.shown.insert(key.session.clone(), shown);
        }
    }

    pub(super) fn follow_the_moved_file(&mut self, old: &FileKey, new: &FileKey) {
        self.show_instead(old, Shown::File(new.clone()));
        let before = self.before.get_mut(&old.session).into_iter().flatten();
        for path in before.filter(|path| **path == old.path) {
            path.clone_from(&new.path);
        }
    }

    pub fn go_back(&mut self, window: &Window, cx: &mut Context<EditorView>) {
        let before = self
            .session
            .as_ref()
            .and_then(|session| self.before.get_mut(session))
            .and_then(Vec::pop);
        if let Some(before) = before {
            self.open_file(&before, Target::default(), Direction::Back, window, cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<EditorView>) {
        if let Some(session) = &self.session {
            self.shown.remove(session);
        }
        self.openings += 1;
        self.is_expanded = false;
        self.menu = None;
        self.forget_the_list(cx);
        self.forget_the_calls();
        self.forget_the_problem_list();
        cx.notify();
    }

    pub fn discard(&mut self, keys: &[FileKey]) {
        for key in keys {
            self.files.remove(key);
        }
    }

    pub fn files_in(&self, session: &SessionId, folder: &Path) -> Vec<FileKey> {
        let files = self.files.of_session(session);
        files
            .filter(|file| file.key.path.starts_with(folder))
            .map(|file| file.key.clone())
            .collect()
    }

    pub fn forget_moved_files(
        &mut self,
        moved: &[FileKey],
        discarded: &[FileKey],
        cx: &mut Context<EditorView>,
    ) {
        for key in moved {
            let has_your_text = self.files.get(key).is_some_and(OpenFile::has_your_text);
            if has_your_text && !discarded.contains(key) {
                continue;
            }
            self.files.remove(key);
            if let Some(before) = self.before.get_mut(&key.session) {
                before.retain(|path| path != &key.path);
            }
            if self.shown.get(&key.session) == Some(&Shown::File(key.clone())) {
                self.shown.remove(&key.session);
            }
        }
        cx.notify();
    }

    pub fn forget(&mut self, session: &SessionId, cx: &mut Context<EditorView>) {
        self.files.forget(session);
        self.shown.remove(session);
        self.before.remove(session);
        cx.notify();
    }

    pub fn show_file(&mut self, key: &FileKey, window: &mut Window, cx: &mut Context<EditorView>) {
        self.openings += 1;
        self.change_to(
            key.session.clone(),
            Shown::File(key.clone()),
            Direction::Forward,
        );
        self.come_to_the_front(window, cx);
        self.watch(cx);
    }

    pub fn text_changed(&mut self, key: &FileKey, cx: &mut Context<EditorView>) {
        if let Some(file) = self.files.get_mut(key) {
            let now = file.now(cx);
            file.compare_with_saved(&now);
            file.symbols.edited();
        }
        self.follow_the_caret(cx);
    }

    fn save_shown_file(&mut self, cx: &mut Context<EditorView>) {
        if let Some(key) = self.shown_file().map(|file| file.key.clone()) {
            self.write(&key, None, cx).detach();
        }
    }

    pub fn save_all(
        &mut self,
        keys: &[FileKey],
        cx: &mut Context<EditorView>,
    ) -> Task<Option<FileKey>> {
        let saving: Vec<_> = keys.iter().map(|key| self.write(key, None, cx)).collect();
        let keys = keys.to_vec();
        cx.background_spawn(async move {
            let saved = join_all(saving).await;
            keys.into_iter()
                .zip(saved)
                .find_map(|(key, is_saved)| (!is_saved).then_some(key))
        })
    }

    pub(super) fn write(
        &mut self,
        key: &FileKey,
        over: Option<DiskFile>,
        cx: &mut Context<EditorView>,
    ) -> Task<bool> {
        let Some(file) = self.files.get(key) else {
            return Task::ready(true);
        };
        let (key, turn, window) = (key.clone(), file.turn.clone(), self.window);
        cx.spawn(async move |view, cx| {
            let _turn = turn.lock().await;
            let writing = view.read_with(cx, |view, cx| view.to_write(&key, over.as_ref(), cx));
            let Ok(Some(writing)) = writing else {
                return true;
            };
            let text = writing.text.clone();
            let saved = cx.background_spawn(async move { writing.save() }).await;
            if let Err(CantSave::ChangedOnDisk | CantSave::DeletedOnDisk) = saved {
                view.update(cx, |view, _| view.read_the_disk_again(&key))
                    .ok();
                look_again(&view, &key, window, cx).await;
            }
            view.update(cx, |view, cx| view.finish_saving(&key, text, saved, cx))
                .unwrap_or(true)
        })
    }

    fn to_write(&self, key: &FileKey, over: Option<&DiskFile>, cx: &App) -> Option<Writing> {
        let file = self.files.get(key)?;
        let is_needed = file.is_unsaved() && !file.is_read_only();
        is_needed.then(|| Writing {
            disk: over.map_or_else(|| file.disk.clone(), |theirs| file.disk.over(theirs)),
            folders: file.folders.clone(),
            text: file.now(cx),
            is_deleted: file.is_deleted(),
            yours: YourLines {
                before: file.saved().clone(),
                after: file.now(cx),
                tako_put_in: file.tako_put_in.clone(),
            },
        })
    }

    fn read_the_disk_again(&mut self, key: &FileKey) {
        if let Some(file) = self.files.get_mut(key) {
            file.looked_at = None;
        }
    }

    fn finish_saving(
        &mut self,
        key: &FileKey,
        text: Rope,
        saved: Result<SavedText, CantSave>,
        cx: &mut Context<EditorView>,
    ) -> bool {
        self.ask_error = self.ask_error.take().filter(|(path, _)| path != &key.path);
        let at = self.moment(key, cx);
        cx.notify();
        let Some(file) = self.files.get_mut(key) else {
            return true;
        };
        let error = match saved {
            Ok(saved) => {
                let now = file.now(cx);
                file.matches(saved.disk, text, at, &now);
                self.say_you_wrote(key, saved.lines_you_wrote, cx);
                self.text_saved(key);
                return true;
            }
            Err(error) => error,
        };
        let is_about_the_disk = matches!(error, CantSave::ChangedOnDisk | CantSave::DeletedOnDisk);
        if file.is_unsaved() && !(is_about_the_disk && file.conflict.is_some()) {
            file.save_error = Some(error);
        }
        !file.is_unsaved()
    }

    fn say_you_wrote(&self, key: &FileKey, lines: u32, cx: &mut Context<EditorView>) {
        let Some((repo, path)) = self.files.get(key).and_then(OpenFile::place_in_a_repo) else {
            return;
        };
        if lines > 0 {
            let wrote = LearnerWroteParams {
                session: key.session.clone(),
                repo,
                path,
                lines,
            };
            self.connection
                .update(cx, |connection, cx| connection.you_wrote(wrote, cx));
        }
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<EditorView>,
    ) {
        self.ask_error = error.and_then(|(source, error)| match source {
            ErrorSource::File { path } => Some((path.clone(), error.clone())),
            ErrorSource::Arm { .. }
            | ErrorSource::Worktree { .. }
            | ErrorSource::Terminal { .. }
            | ErrorSource::Push { .. }
            | ErrorSource::Changes { .. }
            | ErrorSource::PullRequest { .. }
            | ErrorSource::Index
            | ErrorSource::BusinessKnowledge { .. }
            | ErrorSource::Learner
            | ErrorSource::BrainMap { .. }
            | ErrorSource::RepoSettings
            | ErrorSource::Schedule { .. }
            | ErrorSource::Delete { .. } => None,
        });
        cx.notify();
    }

    pub(super) fn focus_the_text(&self, window: &mut Window, cx: &mut Context<EditorView>) {
        if self.focus_the_preview(window, cx) {
            return;
        }
        if let Some(file) = self.shown_file() {
            file.text
                .clone()
                .update(cx, |text, cx| text.focus(window, cx));
        }
    }

    pub fn expand(&mut self, cx: &mut Context<EditorView>) {
        self.is_expanded = true;
        cx.notify();
    }

    pub fn toggle_expand(&mut self, cx: &mut Context<EditorView>) {
        self.is_expanded = !self.is_expanded;
        cx.notify();
    }

    fn shown_now(&self) -> Option<&Shown> {
        self.shown.get(self.session.as_ref()?)
    }

    pub(super) fn session(&self) -> Option<&SessionId> {
        self.session.as_ref()
    }

    pub(super) fn path_that_cant_open(&self) -> Option<&Path> {
        match self.shown_now()? {
            Shown::CantOpen(file) => Some(&file.path),
            Shown::File(_) => None,
        }
    }

    pub(super) fn compares_the_shown_file(&self) -> bool {
        let file = self.shown_file();
        file.is_some_and(|file| file.compare.is_some())
    }

    pub(super) fn is_in_session(&self, session: &SessionId) -> bool {
        self.session.as_ref() == Some(session)
    }

    pub(super) fn folders(&self, session: &SessionId, cx: &App) -> SessionFolders {
        self.connection
            .read(cx)
            .live_sessions()
            .session(session)
            .map(|live| SessionFolders::of(live.info()))
            .unwrap_or_default()
    }

    fn arm_of(&self, place: Option<&Place>, cx: &App) -> Option<String> {
        let folder = &place.filter(|place| place.folder.is_worktree)?.folder.path;
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(self.session.as_ref()?)?;
        let arms = live.info().arms.iter();
        let mut in_the_worktree = arms.filter(|arm| arm.works_in(folder));
        let first = in_the_worktree.next()?;
        let works_on_it = [first]
            .into_iter()
            .chain(in_the_worktree)
            .find(|arm| arm.in_turn);
        Some(match works_on_it {
            Some(arm) => crate::labels::arm_is_on_it(&arm.arm),
            None => first.arm.to_string(),
        })
    }

    fn head_of(&self, place: Option<&Place>, path: &Path, cx: &App) -> Head {
        Head {
            badge: place.map(|place| place.folder.badge.clone()),
            path: shown_path(place, path),
            is_unsaved: false,
            pill: None,
            arm: self.arm_of(place, cx),
            kind: SharedString::default(),
            is_expanded: (!self.has_the_whole_area).then_some(self.is_expanded),
            buttons: Vec::new(),
        }
    }

    fn render_head(&self, shown: Head, cx: &Context<EditorView>) -> impl IntoElement {
        let view = cx.weak_entity();
        let on_expand = move |cx: &mut App| {
            view.update(cx, |view, cx| view.toggle_expand(cx)).ok();
        };
        head(shown, on_expand, cx)
    }

    fn render_cant_open(&self, file: &CantOpen, cx: &Context<EditorView>) -> gpui::Div {
        let shown = Head {
            kind: labels::kind_and_size(&labels::kind_of(file), file.size),
            ..self.head_of(file.place.as_ref(), &file.path, cx)
        };
        div()
            .child(self.render_head(shown, cx))
            .child(cant_open(
                file,
                ask_button("ask-about-open", cx),
                self.ask_error_about(&file.path),
                cx,
            ))
            .children(self.render_list(cx))
            .children(self.render_the_calls(cx))
            .children(self.render_problems(cx))
    }

    fn render_file(&self, file: &OpenFile, cx: &Context<EditorView>) -> gpui::Div {
        let name = file.language.name;
        let shown = Head {
            is_unsaved: file.is_unsaved(),
            pill: file.is_read_only().then_some(Pill::ReadOnly),
            kind: match (file.mode.is_plain, self.language_server_kind(cx)) {
                (true, _) => labels::kind_and_size(name, Some(file.disk.size)),
                (false, Some(ready)) => format!("{name} · {ready}").into(),
                (false, None) => name.into(),
            },
            ..self.head_of(file.disk.place.as_ref(), &file.disk.path, cx)
        };
        let save_error = file.save_error.as_ref();
        if let Some(compare) = &file.compare {
            let shown = Head {
                pill: Some(Pill::Compare),
                arm: None,
                kind: SharedString::default(),
                is_expanded: None,
                buttons: EditorView::compare_buttons(cx),
                ..shown
            };
            return div()
                .child(self.render_head(shown, cx))
                .children(save_error.map(|error| self.save_banner(file, error, cx)))
                .child(compare.render(self.on_disk(file, cx), cx));
        }
        let caret = file.text.read(cx).cursor_position();
        let note = if file.is_read_only() {
            Some(StatusNote::plain(labels::OUTSIDE_THE_FOLDERS))
        } else if file.mode.is_plain {
            Some(StatusNote::plain(labels::PLAIN_MODE))
        } else {
            self.your_part_note(file, cx)
                .or_else(|| self.language_note(file, cx))
        };
        let place_in_the_text = labels::place_in_the_text(caret.line, caret.character);
        div()
            .child(self.render_head(shown, cx))
            .children(self.render_names_row(file, cx))
            .children(save_error.map(|error| self.save_banner(file, error, cx)))
            .children(self.disk_banner(file, cx))
            .child(self.render_text(file, cx))
            .children(self.render_list(cx))
            .children(self.render_the_calls(cx))
            .children(self.render_problems(cx))
            .child(
                status_line(place_in_the_text, note, self.ghost_note(file, cx), cx)
                    .debug_selector(|| "editor-status".to_string()),
            )
    }

    fn render_text(&self, file: &OpenFile, cx: &Context<EditorView>) -> impl IntoElement {
        let palette = cx.palette();
        let view = cx.weak_entity();
        let gap = match file.has_fold_arrows() {
            true => folding::GAP_BEFORE_THE_TEXT,
            false => GAP_AFTER_THE_LINE_NUMBER,
        };
        let gutter = GutterStyle::default()
            .with_gap(px(gap))
            .with_line_number_color(hsla(palette.muted))
            .with_active_line_number_color(hsla(palette.muted));
        let editor = Editor::new(&file.text)
            .aria_label(shown_path(file.disk.place.as_ref(), &file.disk.path))
            .readonly(file.is_read_only())
            .appearance(false)
            .bordered(false)
            .gutter_style(gutter)
            .context_menu(move |menu, window, cx| {
                view.update(cx, |view, cx| view.open_menu(window, cx)).ok();
                menu
            })
            .text_role(TextRole::Mono, cx)
            .line_height(px(ROW_HEIGHT))
            .size_full();
        div()
            .debug_selector(|| "editor-text".to_string())
            .capture_any_mouse_down(
                cx.listener(|view, event, window, cx| view.text_pressed(event, window, cx)),
            )
            .relative()
            .flex_1()
            .min_h_0()
            .child(editor)
            .children(self.render_the_ghost(cx))
    }

    fn save_banner(
        &self,
        file: &OpenFile,
        error: &CantSave,
        cx: &Context<EditorView>,
    ) -> impl IntoElement {
        let path = shown_path(file.disk.place.as_ref(), &file.disk.path);
        let ask = ask_button("ask-about-save", cx);
        let settings = (*error == CantSave::BlockedByMacOs).then(|| open_system_settings(cx));
        let shown = Banner {
            tone: Tone::Error,
            title: labels::cant_save(&path, error),
            detail: labels::after_a_failed_save(error),
            ask_error: self.ask_error_about(&file.disk.path),
        };
        let buttons = settings.into_iter().chain([ask]).collect();
        banner(shown, buttons, cx).debug_selector(|| "save-failed".to_string())
    }

    pub(super) fn ask_error_about(&self, path: &Path) -> Option<SharedString> {
        let (about, error) = self.ask_error.as_ref()?;
        (about == path).then(|| error.clone().into())
    }

    fn what_failed(&self) -> Option<Failure<'_>> {
        match self.shown_now()? {
            Shown::File(key) => {
                let file = self.files.get(key)?;
                let error = file.save_error.as_ref()?;
                let (path, place) = (&file.disk.path, file.disk.place.as_ref());
                Some(Failure {
                    path,
                    place,
                    message: labels::cant_save(&shown_path(place, path), error),
                })
            }
            Shown::CantOpen(file) => {
                let (path, place) = (&file.path, file.place.as_ref());
                Some(Failure {
                    path,
                    place,
                    message: labels::cant_open(&shown_path(place, path), &file.reason),
                })
            }
        }
    }

    fn ask_an_agent(&self, cx: &mut Context<EditorView>) {
        if let Some(failure) = self.what_failed() {
            self.ask_an_agent_about(&failure, cx);
        }
    }

    pub(super) fn ask_an_agent_about(&self, failure: &Failure<'_>, cx: &mut Context<EditorView>) {
        cx.emit(AskAnAgent {
            source: ErrorSource::File {
                path: failure.path.to_path_buf(),
            },
            shown: ShownError {
                message: failure.message.to_string(),
                output: String::new(),
                at: crate::labels::in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: failure.place.map(|place| place.folder.ask_from.clone()),
        });
    }
}

fn ask_button(id: &'static str, cx: &Context<EditorView>) -> Stateful<Div> {
    button(id, ASK_AN_AGENT, ButtonKind::Secondary, cx)
        .debug_selector(|| id.to_string())
        .on_click(cx.listener(|view, _, _, cx| view.ask_an_agent(cx)))
}

impl ShowsFiles for EditorView {
    fn reading_time(&mut self) -> &mut ReadingTime {
        &mut self.reading_time
    }

    fn files_on_screen(&self, cx: &App) -> Vec<OnScreen> {
        let shown = self.shown_file().filter(|file| file.compare.is_none());
        let on_screen = shown.and_then(|file| {
            let (repo, path) = file.place_in_a_repo()?;
            Some(OnScreen {
                lines: self.lines_to_read(file, &path, cx),
                text: FileText {
                    session: file.key.session.clone(),
                    repo,
                    path,
                    version: file.disk.version(),
                },
            })
        });
        on_screen.into_iter().collect()
    }

    fn say_you_read(&self, file: LearnerReadParams, cx: &mut Context<EditorView>) {
        self.connection
            .update(cx, |connection, cx| connection.you_read(file, cx));
    }
}

impl EditorView {
    fn lines_to_read(&self, file: &OpenFile, path: &str, cx: &App) -> u32 {
        let folder = file.disk.place.as_ref().map(|place| &place.folder.path);
        let live = self.connection.read(cx).live_sessions();
        let changed = live
            .worktrees_and_plain_folders(&file.key.session)
            .filter(|worktree| Some(&worktree.worktree) == folder)
            .flat_map(|worktree| &worktree.files)
            .find(|changed| changed.path == path);
        match changed {
            Some(changed) => changed.added.saturating_add(changed.removed),
            None => u32::try_from(file.saved().to_string().lines().count()).unwrap_or(u32::MAX),
        }
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<EditorView>) -> impl IntoElement {
        self.refresh_the_problems(cx);
        self.close_what_needs_your_caret(window, cx);
        self.follow_your_line(cx);
        count_while_drawn(self, window, cx);
        if let Some(preview) = self.render_the_preview(cx) {
            return preview;
        }
        let content = match self.shown_now() {
            Some(Shown::File(key)) => self.files.get(key).map(|file| self.render_file(file, cx)),
            Some(Shown::CantOpen(file)) => Some(self.render_cant_open(file, cx)),
            None => None,
        };
        let editor = place_actions().into_iter().fold(
            content.unwrap_or_else(div),
            |editor, (action, wanted)| {
                editor.on_boxed_action(
                    action.as_ref(),
                    cx.listener(move |view, _: &dyn Action, window, cx| {
                        view.go_to_from_here(wanted, window, cx)
                    }),
                )
            },
        );
        editor
            .id("editor")
            .debug_selector(|| "editor".to_string())
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|view, _: &SaveFile, _, cx| view.save_shown_file(cx)))
            .on_action(cx.listener(|view, _: &GoBackAFile, window, cx| view.go_back(window, cx)))
            .on_action(
                cx.listener(|view, _: &ShowSymbols, window, cx| view.toggle_the_tree(window, cx)),
            )
            .on_action(
                cx.listener(|view, _: &ShowCalls, window, cx| view.show_the_calls(window, cx)),
            )
            .on_action(cx.listener(|view, _: &ShowProblems, window, cx| {
                view.open_the_problems(window, cx);
            }))
            .on_action(cx.listener(|view, _: &NextProblem, window, cx| {
                view.step_to_a_problem(Neighbor::Next, window, cx);
            }))
            .on_action(cx.listener(|view, _: &PreviousProblem, window, cx| {
                view.step_to_a_problem(Neighbor::Previous, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ShowCompletion, _, cx| view.show_completion(cx)))
            .on_action(cx.listener(|view, _: &ShowSignature, _, cx| view.show_signature(cx)))
            .on_action(cx.listener(|view, _: &ShowQuickFixes, _, cx| view.show_fixes(cx)))
            .on_action(cx.listener(|view, _: &Rename, window, cx| view.rename(window, cx)))
            .on_action(cx.listener(|view, _: &UndoRename, window, cx| {
                view.undo_the_rename(window, cx);
            }))
            .capture_action(cx.listener(|view, _: &Undo, window, cx| {
                view.undo_takes_back_the_whole_set(window, cx);
            }))
            .capture_action(cx.listener(|view, _: &Redo, window, cx| {
                view.redo_brings_back_no_half_set(window, cx);
            }))
            .on_action(cx.listener(|view, _: &Format, window, cx| view.format_the_file(window, cx)))
            .on_action(cx.listener(|view, _: &OrganizeImports, window, cx| {
                view.organize_the_imports(window, cx);
            }))
            .capture_action(cx.listener(|view, _: &IndentInline, window, cx| {
                view.tab_takes_a_name(window, cx);
            }))
            .capture_action(cx.listener(|view, _: &IndentInline, window, cx| {
                view.tab_takes_the_line(window, cx);
            }))
            .capture_action(cx.listener(|view, enter: &Enter, window, cx| {
                view.enter_takes_a_name(enter, window, cx);
                view.enter_takes_a_fix(enter, window, cx);
                view.enter_renames(enter, window, cx);
            }))
            .capture_action(cx.listener(|view, _: &Escape, window, cx| {
                view.escape_closes_the_names(cx);
                view.escape_closes_the_fixes(cx);
                view.escape_closes_the_field(window, cx);
            }))
            .capture_action(cx.listener(|view, _: &Escape, window, cx| {
                view.escape_removes_the_ghost(window, cx);
            }))
            .capture_action(cx.listener(|view, _: &MoveUp, _, cx| {
                view.move_in_the_names(-1, cx);
                view.move_in_the_fixes(-1, cx);
            }))
            .capture_action(cx.listener(|view, _: &MoveDown, _, cx| {
                view.move_in_the_names(1, cx);
                view.move_in_the_fixes(1, cx);
            }))
            .on_action(cx.listener(|view, _: &Fold, window, cx| view.fold_here(window, cx)))
            .on_action(cx.listener(|view, _: &Unfold, _, cx| view.unfold_here(cx)))
            .capture_key_down(
                cx.listener(|view, event, window, cx| view.key_pressed(event, window, cx)),
            )
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(hsla(cx.palette().background))
            .children(self.render_hover_card(window, cx))
            .children(self.render_problem_card(window, cx))
            .child(self.render_cards_at_the_line(cx))
            .children(self.render_card(cx))
            .children(self.render_menu(cx))
            .into_any_element()
    }
}
