use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::lock::Mutex;
use gpui::{App, AppContext, Context, Entity, SharedString, Subscription, Window};
use gpui_component::Rope;
use gpui_component::input::{EditorState, InputEditsEvent, InputEvent, LineDecorationCollection};
use tako_protocol::language_server::Indent;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::editor::compare::Compare;
use crate::editor::disk_look::{DiskText, Stamp};
use crate::editor::file_store::{CantSave, DiskFile};
use crate::editor::folders::{Place, SessionFolders};
use crate::editor::folding;
use crate::editor::formatter::Formatter;
use crate::editor::language_server::same_symbol::LitSymbol;
use crate::editor::languages::{self, Language, TextMode};
use crate::editor::symbols::FileSymbols;
use crate::editor::view::EditorView;
use crate::editor::who::Moment;
use crate::labels;

const KEPT_WITH_NO_UNSAVED_TEXT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileKey {
    pub session: SessionId,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsavedFile {
    pub key: FileKey,
    pub badge: String,
    pub path: SharedString,
}

pub struct YourText {
    pub real_path: PathBuf,
    pub text: Rope,
}

pub enum Conflict {
    Changed(Box<DiskText>),
    NotText,
    Deleted,
}

pub struct OpenFile {
    pub key: FileKey,
    pub disk: DiskFile,
    pub folders: SessionFolders,
    pub language: Language,
    pub mode: TextMode,
    pub text: Entity<EditorState>,
    pub save_error: Option<CantSave>,
    pub conflict: Option<Conflict>,
    pub compare: Option<Compare>,
    pub looked_at: Option<Stamp>,
    pub matched_the_disk: Moment,
    pub turn: Arc<Mutex<()>>,
    pub indent: Indent,
    pub another_formatter: Option<Formatter>,
    pub lit_lines: Option<LineDecorationCollection>,
    pub symbols: FileSymbols,
    pub same_symbol: Option<LitSymbol>,
    pub text_before_an_edit: Rope,
    pub tako_put_in: Vec<String>,
    has_your_text: bool,
    saved: Rope,
    _subscriptions: [Subscription; 3],
}

impl OpenFile {
    pub fn new(
        session: SessionId,
        disk: DiskFile,
        text: String,
        folders: SessionFolders,
        now: Moment,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) -> OpenFile {
        let key = FileKey {
            session,
            path: disk.path.clone(),
        };
        let language = languages::language_of(&disk.path);
        let mode = languages::mode_of(&text, language);
        let indent = languages::indent_of(&text, language);
        let grammar = if mode.is_plain {
            languages::PLAIN_TEXT.grammar
        } else {
            language.grammar
        };
        let can_fold = grammar != languages::PLAIN_TEXT.grammar;
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(grammar)
                .tab_size(indent)
                .soft_wrap(mode.wraps)
                .folding(can_fold)
                .indent_guides(false)
                .match_brackets(false)
                .default_value(text)
        });
        if can_fold {
            folding::say_how_many_lines_are_hidden(&state, cx);
            folding::put_the_arrows_next_to_the_text(&state, cx);
        }
        let saved = state.read(cx).text().clone();
        let (changed, edited) = (key.clone(), key.clone());
        let subscriptions = [
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&state, move |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    view.text_changed(&changed, cx);
                }
            }),
            cx.subscribe(&state, move |view, _, event: &InputEditsEvent, cx| {
                view.lines_edited(&edited, event.edits(), cx);
            }),
        ];
        OpenFile {
            key,
            disk,
            folders,
            language,
            mode,
            text: state,
            save_error: None,
            conflict: None,
            compare: None,
            looked_at: None,
            matched_the_disk: now,
            turn: Arc::default(),
            indent: languages::as_an_indent(indent),
            another_formatter: None,
            lit_lines: None,
            symbols: FileSymbols::default(),
            same_symbol: None,
            text_before_an_edit: saved.clone(),
            tako_put_in: Vec::new(),
            has_your_text: false,
            saved,
            _subscriptions: subscriptions,
        }
    }

    pub fn has_fold_arrows(&self) -> bool {
        self.grammar() != languages::PLAIN_TEXT.grammar
    }

    pub fn grammar(&self) -> &'static str {
        if self.mode.is_plain {
            languages::PLAIN_TEXT.grammar
        } else {
            self.language.grammar
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.disk.place.is_none()
    }

    pub fn place_in_a_repo(&self) -> Option<(RepoId, String)> {
        let place = self.disk.place.as_ref()?;
        let path = place.path.to_str()?.to_string();
        Some((place.folder.repo.clone()?, path))
    }

    pub fn as_unsaved(&self) -> UnsavedFile {
        let place = self.disk.place.as_ref();
        UnsavedFile {
            key: self.key.clone(),
            badge: place
                .map(|place| place.folder.badge.clone())
                .unwrap_or_default(),
            path: shown_path(place, &self.disk.path),
        }
    }

    pub fn has_your_text(&self) -> bool {
        self.has_your_text
    }

    pub fn is_unsaved(&self) -> bool {
        self.has_your_text || (self.conflict.is_some() && !self.is_read_only())
    }

    pub fn is_deleted(&self) -> bool {
        matches!(self.conflict, Some(Conflict::Deleted))
    }

    pub fn theirs(&self) -> Option<&DiskText> {
        match &self.conflict {
            Some(Conflict::Changed(theirs)) => Some(theirs),
            Some(Conflict::NotText | Conflict::Deleted) | None => None,
        }
    }

    pub fn now(&self, cx: &App) -> Rope {
        self.text.read(cx).text().clone()
    }

    pub fn saved(&self) -> &Rope {
        &self.saved
    }

    pub fn compare_with_saved(&mut self, now: &Rope) {
        self.has_your_text = *now != self.saved;
    }

    pub fn matches(&mut self, disk: DiskFile, saved: Rope, at: Moment, now: &Rope) {
        self.disk = disk;
        self.saved = saved;
        self.matched_the_disk = at;
        self.save_error = None;
        self.conflict = None;
        self.compare = None;
        self.tako_put_in.clear();
        self.compare_with_saved(now);
    }
}

pub fn shown_path(place: Option<&Place>, path: &Path) -> SharedString {
    match place {
        Some(place) => place.path.display().to_string().into(),
        None => labels::home_path(path, env::home_dir().as_deref()).into(),
    }
}

#[derive(Default)]
pub struct OpenFiles {
    oldest_first: Vec<OpenFile>,
}

impl OpenFiles {
    pub fn get(&self, key: &FileKey) -> Option<&OpenFile> {
        self.oldest_first.iter().find(|file| &file.key == key)
    }

    pub fn get_mut(&mut self, key: &FileKey) -> Option<&mut OpenFile> {
        self.oldest_first.iter_mut().find(|file| &file.key == key)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut OpenFile> {
        self.oldest_first.iter_mut()
    }

    pub fn put(&mut self, file: OpenFile) {
        self.remove(&file.key);
        self.oldest_first.push(file);
        self.drop_the_oldest();
    }

    pub fn use_again(&mut self, key: &FileKey) {
        if let Some(file) = self.remove(key) {
            self.oldest_first.push(file);
        }
    }

    pub fn remove(&mut self, key: &FileKey) -> Option<OpenFile> {
        let place = self.oldest_first.iter().position(|file| &file.key == key)?;
        Some(self.oldest_first.remove(place))
    }

    pub fn forget(&mut self, session: &SessionId) {
        self.oldest_first
            .retain(|file| &file.key.session != session);
    }

    pub fn of_session(&self, session: &SessionId) -> impl Iterator<Item = &OpenFile> {
        let files = self.oldest_first.iter();
        files.filter(move |file| &file.key.session == session)
    }

    pub fn unsaved(&self) -> impl Iterator<Item = &OpenFile> {
        self.oldest_first.iter().filter(|file| file.is_unsaved())
    }

    pub fn unsaved_at(&self, session: &SessionId, path: &Path) -> Option<FileKey> {
        self.unsaved()
            .find(|file| &file.key.session == session && file.disk.was_asked_as(path))
            .map(|file| file.key.clone())
    }

    #[cfg(test)]
    pub fn paths(&self) -> Vec<PathBuf> {
        let files = self.oldest_first.iter();
        files.map(|file| file.key.path.clone()).collect()
    }

    fn drop_the_oldest(&mut self) {
        let clean = self.oldest_first.iter().filter(|file| !file.is_unsaved());
        let mut to_drop = clean.count().saturating_sub(KEPT_WITH_NO_UNSAVED_TEXT);
        self.oldest_first.retain(|file| {
            let is_dropped = to_drop > 0 && !file.is_unsaved();
            to_drop -= usize::from(is_dropped);
            !is_dropped
        });
    }
}
