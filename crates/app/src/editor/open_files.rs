use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use futures::lock::Mutex;
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};
use gpui_component::Rope;
use gpui_component::input::{EditorState, InputEvent};
use tako_protocol::types::SessionId;

use crate::editor::file_store::{CantSave, DiskFile};
use crate::editor::folders::{Place, SessionFolders};
use crate::editor::languages::{self, Language, TextMode};
use crate::editor::view::EditorView;
use crate::labels;

const KEPT_WITH_NO_UNSAVED_TEXT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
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

pub struct OpenFile {
    pub key: FileKey,
    pub disk: DiskFile,
    pub folders: SessionFolders,
    pub language: Language,
    pub mode: TextMode,
    pub text: Entity<EditorState>,
    pub is_unsaved: bool,
    pub save_error: Option<CantSave>,
    pub saving: Arc<Mutex<()>>,
    saved: Rope,
    _subscriptions: [Subscription; 2],
}

impl OpenFile {
    pub fn new(
        session: SessionId,
        disk: DiskFile,
        text: String,
        folders: SessionFolders,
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
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(grammar)
                .tab_size(indent)
                .soft_wrap(mode.wraps)
                .folding(false)
                .indent_guides(false)
                .default_value(text)
        });
        let saved = state.read(cx).text().clone();
        let changed = key.clone();
        let subscriptions = [
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&state, move |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    view.text_changed(&changed, cx);
                }
            }),
        ];
        OpenFile {
            key,
            disk,
            folders,
            language,
            mode,
            text: state,
            is_unsaved: false,
            save_error: None,
            saving: Arc::default(),
            saved,
            _subscriptions: subscriptions,
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.disk.place.is_none()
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

    pub fn compare_with_saved(&mut self, now: &Rope) {
        self.is_unsaved = *now != self.saved;
    }

    pub fn was_saved(&mut self, disk: DiskFile, saved: Rope, now: &Rope) {
        self.disk = disk;
        self.saved = saved;
        self.save_error = None;
        self.compare_with_saved(now);
    }
}

pub fn shown_path(place: Option<&Place>, path: &std::path::Path) -> SharedString {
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

    pub fn unsaved(&self) -> impl Iterator<Item = &OpenFile> {
        self.oldest_first.iter().filter(|file| file.is_unsaved)
    }

    #[cfg(test)]
    pub fn paths(&self) -> Vec<PathBuf> {
        let files = self.oldest_first.iter();
        files.map(|file| file.key.path.clone()).collect()
    }

    fn drop_the_oldest(&mut self) {
        let clean = self.oldest_first.iter().filter(|file| !file.is_unsaved);
        let mut to_drop = clean.count().saturating_sub(KEPT_WITH_NO_UNSAVED_TEXT);
        self.oldest_first.retain(|file| {
            let is_dropped = to_drop > 0 && !file.is_unsaved;
            to_drop -= usize::from(is_dropped);
            !is_dropped
        });
    }
}
