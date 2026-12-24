use std::ops::Range;
use std::path::Path;

use gpui::{App, AppContext, AsyncApp, Context, Task, WeakEntity};
use gpui_component::Rope;
use tako_protocol::language_server::{
    EditAction, EditSet, Fix, FixId, LanguageServerFixesParams, LanguageServerMakeEditsParams,
    TextSpan,
};

use super::NotMade;
use super::preview::{ShownFile, shown_files};
use super::undo::SetKind;
use crate::editor::edit_sets::changes::{FileChange, Sources, places_in};
use crate::editor::language_server::lookup::NoAnswer;
use crate::editor::language_server::places::place_at;
use crate::editor::on_disk::look_again;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

#[derive(Debug, Clone)]
pub struct Asked {
    pub file: FileKey,
    pub wanted: Wanted,
}

#[derive(Debug, Clone)]
pub enum Wanted {
    Rename {
        old: String,
        new: String,
        caret_in_the_name: isize,
    },
    Fix(Fix),
}

pub enum Try {
    First { picked_in: Option<Rope> },
    Again,
}

pub struct MadeSet {
    pub files: Vec<FileChange>,
    pub places: usize,
    pub new_name: Option<TextSpan>,
    pub shown: Vec<ShownFile>,
}

type Asking = Task<Result<(i32, EditSet), NoAnswer>>;

impl Wanted {
    pub fn kind(&self) -> SetKind {
        match self {
            Wanted::Rename { .. } => SetKind::Rename,
            Wanted::Fix(_) => SetKind::Fix,
        }
    }

    fn tries(&self, first: &Try) -> usize {
        match (self, first) {
            (Wanted::Fix(_), Try::First { .. }) => 1,
            (Wanted::Rename { .. }, _) | (_, Try::Again) => 2,
        }
    }

    pub fn name_near(&self, text: &Rope, caret: usize) -> Option<Range<usize>> {
        let Wanted::Rename {
            old,
            caret_in_the_name,
            ..
        } = self
        else {
            return None;
        };
        let start = caret.checked_add_signed(-caret_in_the_name)?;
        let end = start + old.len();
        let is_text =
            end <= text.len() && text.is_char_boundary(start) && text.is_char_boundary(end);
        (is_text && text.slice(start..end) == old.as_str()).then_some(start..end)
    }
}

impl MadeSet {
    pub fn only_in(&self, file: &FileKey) -> Option<&FileChange> {
        let [change] = self.files.as_slice() else {
            return None;
        };
        let path = Some(&file.path);
        let is_only_here = change.path.as_ref() == path && change.old_path.as_ref() == path;
        is_only_here.then_some(change)
    }
}

pub async fn make_a_set(
    view: &WeakEntity<EditorView>,
    asked: &Asked,
    first: Try,
    cx: &mut AsyncApp,
) -> Result<MadeSet, NotMade> {
    let mut this_one = first;
    for _ in 0..asked.wanted.tries(&this_one) {
        match try_to_make_a_set(view, asked, &this_one, cx).await {
            Err(NotMade::TheTextChanged) => this_one = Try::Again,
            made => return made,
        }
    }
    Err(NotMade::TheTextChanged)
}

async fn try_to_make_a_set(
    view: &WeakEntity<EditorView>,
    asked: &Asked,
    this_one: &Try,
    cx: &mut AsyncApp,
) -> Result<MadeSet, NotMade> {
    let is_gone = |_| NotMade::NoAnswer;
    look_at_the_open_files(view, asked, cx).await?;
    let sent = view.update(cx, |view, _| view.when_every_text_is_sent());
    sent.map_err(is_gone)?.await;
    let text = view.update(cx, |view, cx| view.text_of(&asked.file, cx));
    let text = text.map_err(is_gone)?;
    let fix = match (&asked.wanted, this_one) {
        (Wanted::Rename { .. }, _) => None,
        (Wanted::Fix(_), Try::First { picked_in }) if text != *picked_in => {
            return Err(NotMade::TheTextChanged);
        }
        (Wanted::Fix(fix), Try::First { .. }) => Some(fix.id),
        (Wanted::Fix(fix), Try::Again) => Some(find_again(view, asked, fix, cx).await?),
    };
    let asking = view.update(cx, |view, cx| view.ask_for_a_set(asked, fix, cx));
    let asking = asking.map_err(is_gone)?.ok_or(NotMade::NoAnswer)??;
    let (_, set) = asking.await?;
    let (places, new_name) = (places_in(&set), set.new_name);
    let session = &asked.file.session;
    let sources = view.update(cx, |view, cx| {
        (view.open_texts(session, cx), view.folders(session, cx))
    });
    let (open, folders) = sources.map_err(is_gone)?;
    let reading = cx.background_spawn(async move {
        let folders = &folders;
        let files = Sources { open, folders }.read(set)?;
        let shown = shown_files(&files, folders);
        Ok::<_, NotMade>((files, shown))
    });
    let (files, shown) = reading.await?;
    Ok(MadeSet {
        files,
        shown,
        places,
        new_name,
    })
}

async fn look_at_the_open_files(
    view: &WeakEntity<EditorView>,
    asked: &Asked,
    cx: &mut AsyncApp,
) -> Result<(), NotMade> {
    let open = view.update(cx, |view, _| {
        let files = view.files.of_session(&asked.file.session);
        let files = files.map(|file| (file.key.clone(), file.turn.clone()));
        (view.window, files.collect::<Vec<_>>())
    });
    let (window, open) = open.map_err(|_| NotMade::NoAnswer)?;
    for (key, turn) in open {
        let _turn = turn.lock().await;
        look_again(view, &key, window, cx).await;
    }
    Ok(())
}

async fn find_again(
    view: &WeakEntity<EditorView>,
    asked: &Asked,
    fix: &Fix,
    cx: &mut AsyncApp,
) -> Result<FixId, NotMade> {
    let finding = view.update(cx, |view, cx| {
        view.ask_for_fixes_again(&asked.file.path, cx)
    });
    let finding = finding.ok().flatten().ok_or(NotMade::NoAnswer)?;
    let found = finding.await?;
    let is_it = |found: &&Fix| found.title == fix.title && found.kind == fix.kind;
    let fix = found.iter().find(is_it).map(|fix| fix.id);
    fix.ok_or(NotMade::Refused(None))
}

impl EditorView {
    pub(super) fn text_of(&self, file: &FileKey, cx: &App) -> Option<Rope> {
        let shown = self.shown_file().filter(|shown| shown.key == *file)?;
        Some(shown.now(cx))
    }

    fn ask_for_a_set(
        &mut self,
        asked: &Asked,
        fix: Option<FixId>,
        cx: &mut Context<EditorView>,
    ) -> Option<Result<Asking, NotMade>> {
        let file = self.shown_file().filter(|file| file.key == asked.file)?;
        let (text, caret) = (file.now(cx), file.text.read(cx).cursor());
        let action = match (&asked.wanted, fix) {
            (Wanted::Fix(_), id) => EditAction::Fix { id: id? },
            (Wanted::Rename { new, .. }, _) => {
                let Some(name) = asked.wanted.name_near(&text, caret) else {
                    return Some(Err(NotMade::Refused(None)));
                };
                EditAction::Rename {
                    at: place_at(&text, name.start),
                    name: new.clone(),
                }
            }
        };
        let asked_in = asked.file.path.clone();
        self.ask_or_say_why(
            &asked.file.path,
            move |version, connection, cx| {
                let params = LanguageServerMakeEditsParams {
                    path: asked_in,
                    version,
                    action,
                };
                connection.make_edits(params, cx)
            },
            cx,
        )
        .map(Ok)
    }

    fn ask_for_fixes_again(
        &mut self,
        path: &Path,
        cx: &mut Context<EditorView>,
    ) -> Option<Task<Result<Vec<Fix>, NotMade>>> {
        let span = self.selected_span(cx)?;
        let asked_in = path.to_path_buf();
        let asking = self.ask_or_say_why(
            path,
            move |version, connection, cx| {
                let params = LanguageServerFixesParams {
                    path: asked_in,
                    version,
                    span,
                };
                connection.find_fixes(params, cx)
            },
            cx,
        )?;
        Some(cx.background_spawn(async move {
            let (_, found) = asking.await?;
            Ok(found.fixes)
        }))
    }

    pub(super) fn selected_span(&self, cx: &App) -> Option<TextSpan> {
        let file = self.shown_file()?;
        let (text, selected) = (file.now(cx), file.text.read(cx).selected_range());
        Some(TextSpan {
            start: place_at(&text, selected.start),
            end: place_at(&text, selected.end),
        })
    }
}
