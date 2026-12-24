use std::ops::Range;

use gpui::{App, AppContext, Context, Entity, Focusable, Subscription, Window};
use gpui_component::input::{Enter, InputEvent, InputState};
use tako_protocol::language_server::{LanguageServerCanRenameParams, TextSpan};

use super::asking::{Asked, MadeSet, Try, Wanted, make_a_set};
use super::{Made, NotMade, labels};
use crate::editor::language_server::labels::NO_SERVER_RUNS;
use crate::editor::language_server::places::{offset_of, place_at};
use crate::editor::language_server::reason::{AskedFor, Reason, WhyNot};
use crate::editor::language_server::status::ServerNote;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

pub struct RenameField {
    pub(super) file: FileKey,
    pub(super) name: Range<usize>,
    pub(super) old: String,
    pub(super) opened_by: OpenedBy,
    pub(super) input: Entity<InputState>,
    pub(super) says: FieldSays,
    _events: Subscription,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenedBy {
    Rename,
    ARefactoring,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldSays {
    WhichKeys,
    ThatItFindsUses,
    WhyNot(String),
}

impl EditorView {
    pub(in crate::editor) fn rename(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(key) = self.file_to_change() else {
            return;
        };
        let Some(file) = self.shown_file() else {
            return;
        };
        let caret = file.text.read(cx).cursor();
        let at = place_at(&file.now(cx), caret);
        self.close_hover_card(cx);
        self.close_the_names(cx);
        self.close_the_problem_card(cx);
        self.language.reason = None;
        self.language.edits.menu = None;
        self.language.edits.field = None;
        if !self.a_server_can_answer(cx) {
            return self.say_why_not(WhyNot::NoServerAnswers, AskedFor::Rename, caret, cx);
        }
        let path = key.path.clone();
        let asking = self.ask_or_say_why(
            &key.path,
            move |version, connection, cx| {
                connection.can_rename(LanguageServerCanRenameParams { path, version, at }, cx)
            },
            cx,
        );
        let Some(asking) = asking else {
            return;
        };
        self.language.edits.making = Some(cx.spawn_in(window, async move |view, cx| {
            let answer = asking.await.map_err(NotMade::from);
            view.update_in(cx, |view, window, cx| match answer {
                Ok((_, found)) => {
                    view.open_the_field(&key, found.name, OpenedBy::Rename, window, cx);
                }
                Err(why) => view.say_why_it_cant_rename(&key, why, caret, cx),
            })
            .ok();
        }));
    }

    fn say_why_it_cant_rename(
        &mut self,
        file: &FileKey,
        why: NotMade,
        caret: usize,
        cx: &mut Context<EditorView>,
    ) {
        if !self.shows(file) {
            return;
        }
        match why {
            NotMade::NoAnswer => self.say_why_not(WhyNot::NoAnswer, AskedFor::Rename, caret, cx),
            NotMade::Refused(why) => {
                let reason = Reason::new(labels::CANT_RENAME_THIS, AskedFor::Rename).because(why);
                self.show_the_reason(reason, caret, cx);
            }
            NotMade::TheTextChanged | NotMade::HasUnsavedText(_) => {}
        }
    }

    pub(super) fn open_the_field(
        &mut self,
        file: &FileKey,
        name: TextSpan,
        opened_by: OpenedBy,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(shown) = self.shown_file().filter(|shown| shown.key == *file) else {
            return;
        };
        let text = shown.now(cx);
        let name = offset_of(&text, name.start)..offset_of(&text, name.end);
        let old = text.slice(name.clone()).to_string();
        let caret = shown.text.read(cx).cursor();
        if !(name.start..=name.end).contains(&caret) {
            shown.text.clone().update(cx, |state, cx| {
                state.set_selected_range(name.start..name.start, cx);
            });
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(old.clone()));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..old.len(), cx);
        });
        let events = cx.subscribe(&input, |view, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                view.you_typed_in_the_field(cx);
            }
        });
        self.language.edits.field = Some(RenameField {
            file: file.clone(),
            name,
            old,
            opened_by,
            input,
            says: FieldSays::WhichKeys,
            _events: events,
        });
        cx.notify();
    }

    fn you_typed_in_the_field(&mut self, cx: &mut Context<EditorView>) {
        if let Some(field) = &mut self.language.edits.field {
            field.says = FieldSays::WhichKeys;
            self.language.edits.making = None;
            cx.notify();
        }
    }

    pub(in crate::editor) fn enter_renames(
        &mut self,
        enter: &Enter,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(field) = &self.language.edits.field else {
            return;
        };
        if !Enter::is_primary(enter) || !field.input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        cx.stop_propagation();
        let new = field.input.read(cx).value().trim().to_string();
        if new == field.old {
            self.cancel_the_rename(window, cx);
            return;
        }
        if field.says == FieldSays::ThatItFindsUses {
            return;
        }
        let Some(caret_in_the_name) = self.caret_in_the_name(cx) else {
            return;
        };
        let Some(field) = &mut self.language.edits.field else {
            return;
        };
        field.says = FieldSays::ThatItFindsUses;
        let wanted = Wanted::Rename {
            old: field.old.clone(),
            new,
            caret_in_the_name,
        };
        let asked = Asked {
            file: field.file.clone(),
            wanted,
        };
        self.make_and_show_a_set(asked, window, cx);
        cx.notify();
    }

    #[cfg(test)]
    pub fn say_that_it_finds_uses(&mut self, cx: &mut Context<EditorView>) {
        if let Some(field) = &mut self.language.edits.field {
            field.says = FieldSays::ThatItFindsUses;
            cx.notify();
        }
    }

    fn caret_in_the_name(&self, cx: &App) -> Option<isize> {
        let name = &self.language.edits.field.as_ref()?.name;
        let caret = self.shown_file()?.text.read(cx).cursor();
        isize::try_from(caret)
            .ok()?
            .checked_sub_unsigned(name.start)
    }

    pub(super) fn make_and_show_a_set(
        &mut self,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let picked_in = self.text_of(&asked.file, cx);
        self.language.edits.making = Some(cx.spawn_in(window, async move |view, cx| {
            let made = make_a_set(&view, &asked, Try::First { picked_in }, cx).await;
            let applied = view.update_in(cx, |view, window, cx| {
                view.apply_here_or_show_the_preview(&asked, made, window, cx)
            });
            if let Ok(Some(here)) = applied {
                view.update_in(cx, |view, window, cx| {
                    view.say_what_it_changed_here(&asked, here, window, cx);
                })
                .ok();
            }
        }));
    }

    fn apply_here_or_show_the_preview(
        &mut self,
        asked: &Asked,
        made: Result<MadeSet, NotMade>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) -> Option<ChangedHere> {
        if !self.shows(&asked.file) {
            return None;
        }
        let set = match made {
            Ok(set) => set,
            Err(why) => {
                self.say_why_there_is_no_set(asked, why, window, cx);
                return None;
            }
        };
        if set.files.is_empty() {
            self.close_the_field(window, cx);
            return None;
        }
        let Some(made) = set.only_in(&asked.file).and_then(Made::from_change) else {
            self.language.edits.field = None;
            self.open_the_preview(asked, set, window, cx);
            return None;
        };
        self.close_the_field(window, cx);
        if let Err(why) = self.apply(&asked.file, &made, window, cx) {
            self.say_why_there_is_no_set(asked, why, window, cx);
            return None;
        }
        Some(ChangedHere {
            places: set.places,
            new_name: set.new_name,
        })
    }

    fn say_what_it_changed_here(
        &mut self,
        asked: &Asked,
        here: ChangedHere,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let says = match &asked.wanted {
            Wanted::Rename { .. } => Some(labels::renamed_in_places(here.places)),
            Wanted::Fix(fix) => labels::extracted(&fix.title),
        };
        if let Some(says) = says {
            self.say_for_a_moment(&asked.file, ServerNote::plain(says), cx);
        }
        if let Some(name) = here.new_name {
            self.open_the_field(&asked.file, name, OpenedBy::ARefactoring, window, cx);
        }
    }

    pub(super) fn say_why_there_is_no_set(
        &mut self,
        asked: &Asked,
        why: NotMade,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        match &asked.wanted {
            Wanted::Rename { new, .. } => {
                let why = self.why_it_cant_rename(&asked.file, why, cx);
                if self.language.edits.field.is_none() {
                    self.open_the_field_again(asked, new, window, cx);
                }
                match &mut self.language.edits.field {
                    Some(field) => field.says = FieldSays::WhyNot(why),
                    None => self.show_why_it_cant_rename(why, cx),
                }
                cx.notify();
            }
            Wanted::Fix(_) => self.say_why_the_fix_didnt_apply(why, cx),
        }
    }

    fn why_it_cant_rename(&self, file: &FileKey, why: NotMade, cx: &App) -> String {
        match why {
            NotMade::HasUnsavedText(path) => labels::save_it_first_then_rename(&path),
            NotMade::Refused(Some(why)) => why,
            NotMade::Refused(None) | NotMade::TheTextChanged => {
                labels::THE_FILE_CHANGED_IN_THE_MEANTIME.to_string()
            }
            NotMade::NoAnswer => {
                let why = self.why_no_answer_about(&file.path, cx);
                why.unwrap_or_else(|| NO_SERVER_RUNS.to_string())
            }
        }
    }

    fn show_why_it_cant_rename(&mut self, why: String, cx: &mut Context<EditorView>) {
        let caret = self.shown_file().map(|file| file.text.read(cx).cursor());
        let reason = Reason::new(labels::CANT_RENAME_THIS, AskedFor::Rename).because(Some(why));
        self.show_the_reason(reason, caret.unwrap_or_default(), cx);
    }

    fn open_the_field_again(
        &mut self,
        asked: &Asked,
        new: &str,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let name = self.shown_file().and_then(|file| {
            let (text, caret) = (file.now(cx), file.text.read(cx).cursor());
            let name = asked.wanted.name_near(&text, caret)?;
            Some(TextSpan {
                start: place_at(&text, name.start),
                end: place_at(&text, name.end),
            })
        });
        let Some(name) = name else {
            return;
        };
        self.open_the_field(&asked.file, name, OpenedBy::Rename, window, cx);
        if let Some(field) = &self.language.edits.field {
            let new = new.to_string();
            field.input.clone().update(cx, |input, cx| {
                input.set_value(new, window, cx);
            });
        }
    }

    pub(in crate::editor) fn escape_closes_the_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if self.language.edits.field.is_some() {
            self.cancel_the_rename(window, cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn cancel_the_rename(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        self.language.edits.making = None;
        self.close_the_field(window, cx);
    }

    pub(super) fn close_the_field(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if self.language.edits.field.take().is_some() {
            self.focus_the_text(window, cx);
            cx.notify();
        }
    }
}

struct ChangedHere {
    places: usize,
    new_name: Option<TextSpan>,
}
