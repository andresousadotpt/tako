mod diffs;
mod view;

use std::path::Path;
use std::rc::Rc;

use gpui::{App, Context, FocusHandle, KeyBinding, Task, Window, actions};
use tako_protocol::arm::ArmId;

use self::diffs::SetDiffs;
pub use self::diffs::{ShownFile, shown_files};
use super::asking::{Asked, MadeSet, Try, make_a_set};
use super::changing_files::{Change, Direction, NotChanged, change_files};
use super::{NotMade, labels};
use crate::editor::edit_sets::changes::FileChange;
use crate::editor::edit_sets::disk_steps::Stopped;
use crate::editor::open_files::FileKey;
use crate::editor::view::{EditorView, Failure};

pub const KEY_CONTEXT: &str = "EditPreview";

actions!(tako, [CancelTheEdits, ApplyTheEdits]);

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("escape", CancelTheEdits, context),
        KeyBinding::new("cmd-enter", ApplyTheEdits, context),
    ]);
}

pub struct EditPreview {
    asked: Asked,
    state: State,
    news: Option<News>,
    set: Option<ShownSet>,
    keys: FocusHandle,
    _making: Option<Task<()>>,
}

struct ShownSet {
    files: Vec<FileChange>,
    places: usize,
    diffs: Rc<SetDiffs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    ToMake,
    Making,
    Ready,
    WaitingForTheArm,
    Applying,
}

enum News {
    Changed(String),
    CantSave(Stopped),
}

impl EditorView {
    fn preview_of(&self, file: &FileKey) -> Option<&EditPreview> {
        let preview = self.language.edits.previews.get(&file.session)?;
        (preview.asked.file == *file).then_some(preview)
    }

    fn preview_of_mut(&mut self, file: &FileKey) -> Option<&mut EditPreview> {
        let preview = self.language.edits.previews.get_mut(&file.session)?;
        (preview.asked.file == *file).then_some(preview)
    }

    pub(in crate::editor) fn shown_preview(&self) -> Option<&EditPreview> {
        self.preview_of(&self.shown_file()?.key)
    }

    fn shown_preview_mut(&mut self) -> Option<&mut EditPreview> {
        let file = self.shown_file()?.key.clone();
        self.preview_of_mut(&file)
    }

    pub(in crate::editor) fn focus_the_preview(&self, window: &mut Window, cx: &mut App) -> bool {
        let preview = self.shown_preview();
        if let Some(preview) = preview {
            preview.keys.focus(window, cx);
        }
        preview.is_some()
    }

    pub(super) fn open_the_preview(
        &mut self,
        asked: &Asked,
        set: MadeSet,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let preview = EditPreview {
            asked: asked.clone(),
            state: State::Ready,
            news: None,
            set: Some(ShownSet::new(set, cx)),
            keys: cx.focus_handle(),
            _making: None,
        };
        let session = asked.file.session.clone();
        self.language.edits.previews.insert(session, preview);
        self.come_to_the_front(window, cx);
    }

    pub(super) fn keep_the_previews_up_to_date(&mut self, cx: &mut Context<EditorView>) {
        let mut previews = std::mem::take(&mut self.language.edits.previews);
        previews.retain(|_, preview| {
            preview.state == State::Applying || self.is_shown_in_its_session(&preview.asked.file)
        });
        self.language.edits.previews = previews;
        let Some(preview) = self.shown_preview() else {
            return;
        };
        let must_make = match preview.state {
            State::ToMake => true,
            State::WaitingForTheArm => self.arm_at_work(&preview.asked.file, cx).is_none(),
            State::Making | State::Ready | State::Applying => false,
        };
        if must_make {
            self.make_the_set_again(cx);
        }
    }

    pub(in crate::editor) fn show_what_the_arm_does(&self, cx: &mut Context<EditorView>) {
        if self.shown_preview().is_some() {
            cx.notify();
        }
    }

    fn make_the_set_again(&mut self, cx: &mut Context<EditorView>) {
        let window = self.window;
        let Some(preview) = self.shown_preview_mut() else {
            return;
        };
        preview.state = State::Making;
        let asked = preview.asked.clone();
        let making = cx.spawn(async move |view, cx| {
            let made = make_a_set(&view, &asked, Try::Again, cx).await;
            let show = window.update(cx, |_, window, cx| {
                view.update(cx, |view, cx| view.made_again(&asked, made, window, cx))
            });
            show.flatten().ok();
        });
        preview._making = Some(making);
        cx.notify();
    }

    #[cfg(test)]
    pub fn show_that_it_makes_the_set(&mut self, cx: &mut Context<EditorView>) {
        if let Some(preview) = self.shown_preview_mut() {
            preview.state = State::Making;
            cx.notify();
        }
    }

    fn made_again(
        &mut self,
        asked: &Asked,
        made: Result<MadeSet, NotMade>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let is_shown = self.shows(&asked.file);
        let Some(preview) = self.preview_of_mut(&asked.file) else {
            return;
        };
        cx.notify();
        match made {
            Ok(set) if !set.files.is_empty() => {
                preview.set = Some(ShownSet::new(set, cx));
                preview.state = State::Ready;
            }
            Err(_) if !is_shown => preview.state = State::ToMake,
            Ok(_) => self.close_the_preview(&asked.file, window, cx),
            Err(why) => {
                self.close_the_preview(&asked.file, window, cx);
                self.say_why_there_is_no_set(asked, why, window, cx);
            }
        }
    }

    fn close_the_preview(
        &mut self,
        file: &FileKey,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if self.preview_of(file).is_none() {
            return;
        }
        let is_shown = self.shows(file);
        self.language.edits.previews.remove(&file.session);
        if is_shown {
            self.focus_the_text(window, cx);
        }
        cx.notify();
    }

    fn cancel_the_edits(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let preview = self.shown_preview();
        let Some(preview) = preview.filter(|preview| preview.state != State::Applying) else {
            return;
        };
        let file = preview.asked.file.clone();
        self.close_the_preview(&file, window, cx);
    }

    fn wait_for_the_arm(&mut self, cx: &mut Context<EditorView>) {
        if let Some(preview) = self.shown_preview_mut() {
            preview.state = State::WaitingForTheArm;
            preview.news = None;
            cx.notify();
        }
    }

    fn arm_in_the_way(&self, preview: &EditPreview, cx: &App) -> Option<ArmId> {
        match preview.state {
            State::Ready | State::WaitingForTheArm => self.arm_at_work(&preview.asked.file, cx),
            State::ToMake | State::Making | State::Applying => None,
        }
    }

    fn can_apply(&self, preview: &EditPreview, cx: &App) -> bool {
        preview.state == State::Ready && self.arm_in_the_way(preview, cx).is_none()
    }

    fn apply_the_edits(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let preview = self.shown_preview();
        if !preview.is_some_and(|preview| self.can_apply(preview, cx)) {
            return;
        }
        let Some(preview) = self.shown_preview_mut() else {
            return;
        };
        let Some(set) = &preview.set else {
            return;
        };
        let asked = preview.asked.clone();
        let change = Change {
            asked_in: asked.file.clone(),
            files: set.files.clone(),
            direction: Direction::Apply,
        };
        preview.state = State::Applying;
        preview.news = None;
        cx.notify();
        let applying = cx.spawn_in(window, async move |view, cx| {
            let changed = change_files(&view, change, cx).await;
            let shown = view.update_in(cx, |view, window, cx| {
                view.applied(&asked, changed, window, cx)
            });
            if let Ok(Some(shown)) = shown {
                view.update(cx, |view, cx| view.say_what_it_changed(&shown, cx))
                    .ok();
            }
        });
        applying.detach();
    }

    fn applied(
        &mut self,
        asked: &Asked,
        changed: Result<Vec<FileChange>, NotChanged>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) -> Option<FileKey> {
        let why = match changed {
            Ok(files) => {
                let now_at = files.iter().find_map(|file| {
                    let was_here = file.old_path.as_ref() == Some(&asked.file.path);
                    was_here.then(|| file.path.clone())?
                });
                let shown = FileKey {
                    path: now_at.unwrap_or_else(|| asked.file.path.clone()),
                    ..asked.file.clone()
                };
                if self.preview_of(&asked.file).is_some() {
                    self.language.edits.previews.remove(&asked.file.session);
                }
                self.remember_the_set(&shown, asked.wanted.kind(), files);
                if self.shows(&shown) {
                    self.focus_the_text(window, cx);
                }
                cx.notify();
                return Some(shown);
            }
            Err(why) => why,
        };
        let preview = self.preview_of_mut(&asked.file)?;
        preview.state = match why {
            NotChanged::TextChanged(path) => {
                preview.news = Some(News::Changed(labels::name_of(&path)));
                State::ToMake
            }
            NotChanged::Stopped(stopped) => {
                preview.start_with(&stopped.path, cx);
                preview.news = Some(News::CantSave(stopped));
                State::Ready
            }
            NotChanged::AnArmWorks | NotChanged::TheEditorIsGone => State::Ready,
        };
        cx.notify();
        None
    }

    fn ask_about_the_edits(&self, cx: &mut Context<EditorView>) {
        let news = self
            .shown_preview()
            .and_then(|preview| preview.news.as_ref());
        let Some(News::CantSave(stopped)) = news else {
            return;
        };
        let session = self.shown_file().map(|file| &file.key.session);
        let place = session.and_then(|session| self.folders(session, cx).place_of(&stopped.path));
        let failure = Failure {
            path: &stopped.path,
            place: place.as_ref(),
            message: labels::cant_change(stopped).into(),
        };
        self.ask_an_agent_about(&failure, cx);
    }
}

impl EditPreview {
    fn start_with(&mut self, path: &Path, cx: &mut App) {
        if let Some(set) = &mut self.set {
            set.diffs = Rc::new(set.diffs.starting_with(path, cx));
        }
    }
}

impl ShownSet {
    fn new(set: MadeSet, cx: &mut App) -> ShownSet {
        ShownSet {
            files: set.files,
            places: set.places,
            diffs: Rc::new(SetDiffs::new(set.shown, cx)),
        }
    }
}
