use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Action, AppContext, AsyncApp, Context, MouseButton, MouseDownEvent, Task, WeakEntity, Window,
};
use gpui_component::input::{InputHitArea, RopeExt};
use tako_protocol::language_server::{FilePlace, LanguageServerPlaces, PlaceKind, TextPlace};

use super::asked::{AfterNoAnswer, AskedAt, after_no_answer};
use super::lookup::AskedBy;
use super::place_list::Content;
use super::place_rows::PlaceRows;
use crate::actions::{
    FindUses, GoToDeclaration, GoToDefinition, GoToImplementations, GoToTypeDefinition,
};
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

const FOUND_NONE_SHOWS_FOR: Duration = Duration::from_secs(3);
const WAIT_BEFORE_THE_LIST_SAYS_SO: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    DefinitionOrUses,
    Only(PlaceKind),
}

#[derive(Clone)]
pub struct Asked {
    pub(super) at: AskedAt,
    wanted: Wanted,
}

pub struct Asking {
    pub(super) asked: Asked,
    pub(super) kind: PlaceKind,
    _answer: Task<()>,
    _says_that_it_waits: Task<()>,
}

pub struct FoundNone {
    pub(super) file: FileKey,
    pub(super) kind: PlaceKind,
    _goes_away: Task<()>,
}

enum Answer {
    Found(Rc<LanguageServerPlaces>),
    Failed,
    NotNow,
}

pub fn place_actions() -> [(Box<dyn Action>, Wanted); 5] {
    [
        (Box::new(GoToDefinition), Wanted::DefinitionOrUses),
        (
            Box::new(GoToDeclaration),
            Wanted::Only(PlaceKind::Declaration),
        ),
        (
            Box::new(GoToTypeDefinition),
            Wanted::Only(PlaceKind::TypeDefinition),
        ),
        (
            Box::new(GoToImplementations),
            Wanted::Only(PlaceKind::Implementation),
        ),
        (Box::new(FindUses), Wanted::Only(PlaceKind::Uses)),
    ]
}

pub fn wanted_by(action: &dyn Action) -> Option<Wanted> {
    place_actions()
        .into_iter()
        .find(|(place_action, _)| place_action.partial_eq(action))
        .map(|(_, wanted)| wanted)
}

impl Wanted {
    fn first_kind(self) -> PlaceKind {
        match self {
            Wanted::DefinitionOrUses => PlaceKind::Definition,
            Wanted::Only(kind) => kind,
        }
    }
}

impl Asked {
    fn is_on(&self, place: &FilePlace) -> bool {
        is_the_place(place, &self.at.file.path, self.at.word_starts_at)
    }
}

pub(super) fn is_the_place(place: &FilePlace, path: &Path, word_starts_at: TextPlace) -> bool {
    let length = place.name.end - place.name.start;
    let columns = place.at.column..=place.at.column + length;
    place.path == path
        && place.at.line == word_starts_at.line
        && columns.contains(&word_starts_at.column)
}

impl Answer {
    fn is_empty(&self) -> bool {
        matches!(self, Answer::Found(found) if found.places.is_empty())
    }

    fn has(&self, is_it: impl Fn(&FilePlace) -> bool) -> bool {
        matches!(self, Answer::Found(found) if found.places.iter().any(is_it))
    }
}

async fn what_fits(
    view: &WeakEntity<EditorView>,
    asked: &Asked,
    cx: &mut AsyncApp,
) -> (PlaceKind, Answer) {
    if let Wanted::Only(kind) = asked.wanted {
        return (kind, answer(view, asked, kind, cx).await);
    }
    let definitions = answer(view, asked, PlaceKind::Definition, cx).await;
    if !definitions.is_empty() && !definitions.has(|place| asked.is_on(place)) {
        return (PlaceKind::Definition, definitions);
    }
    let uses = answer(view, asked, PlaceKind::Uses, cx).await;
    if definitions.is_empty() && uses.is_empty() {
        return (PlaceKind::Definition, definitions);
    }
    (PlaceKind::Uses, uses)
}

async fn answer(
    view: &WeakEntity<EditorView>,
    asked: &Asked,
    kind: PlaceKind,
    cx: &mut AsyncApp,
) -> Answer {
    loop {
        let finding = view.update(cx, |view, cx| view.find_what_you_asked(asked, kind, cx));
        let Ok(Some(finding)) = finding else {
            return Answer::NotNow;
        };
        if let Some(found) = finding.await {
            return Answer::Found(found);
        }
        let says_that_it_waits = EditorView::say_that_it_waits;
        match after_no_answer(view, &asked.at, says_that_it_waits, cx).await {
            AfterNoAnswer::AskAgain => {}
            AfterNoAnswer::Failed => return Answer::Failed,
            AfterNoAnswer::NotNow => return Answer::NotNow,
        }
    }
}

impl EditorView {
    pub(in crate::editor) fn text_pressed(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.close_hover_card(cx);
        let is_cmd_click = event.button == MouseButton::Left
            && event.modifiers.secondary(cx)
            && !event.modifiers.alt
            && window.is_window_active();
        if !is_cmd_click || self.shown_link().is_none() {
            return;
        }
        let hit = self
            .shown_file()
            .and_then(|file| file.text.read(cx).hit_test(event.position));
        if let Some(InputHitArea::Text { offset, .. }) = hit.map(|hit| hit.area) {
            cx.stop_propagation();
            self.go_to(Wanted::DefinitionOrUses, offset, window, cx);
        }
    }

    pub fn go_to_from_here(
        &mut self,
        wanted: Wanted,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let offset = self.under_the_mouse_or_at_the_caret(cx);
        self.go_to(wanted, offset, window, cx);
    }

    pub(super) fn put_the_caret_at(
        &mut self,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.close_hover_card(cx);
        if let Some(text) = self.shown_file().map(|file| file.text.clone()) {
            text.update(cx, |state, cx| {
                let position = state.text().offset_to_position(offset);
                state.set_cursor_position(position, window, cx);
            });
        }
    }

    pub(super) fn go_to(
        &mut self,
        wanted: Wanted,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.put_the_caret_at(offset, window, cx);
        if let Some(at) = self.asked_at(offset, cx) {
            self.ask(Asked { at, wanted }, window, cx);
        }
    }

    pub(super) fn ask(&mut self, asked: Asked, window: &Window, cx: &mut Context<EditorView>) {
        self.stop_asking_for_calls();
        let folders = self.folders(&asked.at.file.session, cx);
        let question = asked.clone();
        let answer = cx.spawn_in(window, async move |view, cx| {
            let (kind, answer) = what_fits(&view, &question, cx).await;
            let rows = match &answer {
                Answer::Found(found) => {
                    let places = found.places.clone();
                    let total = found.total;
                    let rows = async move { PlaceRows::new(places, total, &folders) };
                    Some(cx.background_spawn(rows).await)
                }
                Answer::Failed | Answer::NotNow => None,
            };
            view.update_in(cx, |view, window, cx| {
                view.language.asking = None;
                match (rows, answer) {
                    (Some(rows), _) => view.found(question, kind, rows, window, cx),
                    (None, Answer::Failed) => {
                        let failed = Content::Failed {
                            has_stopped: view.has_stopped(&question.at, cx),
                        };
                        view.fill_the_list(question, kind, failed, window, cx);
                    }
                    (None, _) => view.close_a_waiting_list(cx),
                }
            })
            .ok();
        });
        let says_that_it_waits = cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(WAIT_BEFORE_THE_LIST_SAYS_SO)
                .await;
            view.update(cx, |view, cx| view.say_that_it_waits(cx)).ok();
        });
        self.language.asking = Some(Asking {
            kind: asked.wanted.first_kind(),
            asked,
            _answer: answer,
            _says_that_it_waits: says_that_it_waits,
        });
    }

    fn find_what_you_asked(
        &mut self,
        asked: &Asked,
        kind: PlaceKind,
        cx: &mut Context<EditorView>,
    ) -> Option<super::lookup::Finding> {
        if let Some(asking) = &mut self.language.asking {
            asking.kind = kind;
        }
        if self.waits_in_the_list() {
            self.say_that_it_waits(cx);
        }
        let at = &asked.at;
        self.find_places(kind, AskedBy::You, &at.file.path, &at.text, at.offset, cx)
    }

    fn say_that_it_waits(&mut self, cx: &mut Context<EditorView>) {
        let Some(asking) = &self.language.asking else {
            return;
        };
        let (asked, kind) = (asking.asked.clone(), asking.kind);
        if self.will_answer(&asked.at, cx) {
            self.show_list(asked, kind, Content::Waiting, cx);
        }
    }

    fn found(
        &mut self,
        asked: Asked,
        kind: PlaceKind,
        rows: PlaceRows,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let is_still_there = self.still_asks(&asked.at, cx);
        match rows.places() {
            [] if kind == PlaceKind::Uses && !asked.at.name.is_empty() => {
                self.fill_the_list(asked, kind, Content::None, window, cx);
            }
            [] => {
                self.close_a_waiting_list(cx);
                if is_still_there {
                    self.say_it_found_none(asked.at.file, kind, cx);
                }
            }
            [only] if is_still_there => {
                let only = only.clone();
                self.close_a_waiting_list(cx);
                self.open_place(&only, window, cx);
            }
            _ => self.fill_the_list(asked, kind, Content::found(rows), window, cx),
        }
    }

    fn fill_the_list(
        &mut self,
        asked: Asked,
        kind: PlaceKind,
        content: Content,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let is_still_there = self.still_asks(&asked.at, cx);
        if is_still_there || self.waits_in_the_list() {
            self.show_list(asked, kind, content, cx);
        }
        if is_still_there {
            self.show_the_caret_and_focus_the_rows(window, cx);
        }
    }

    fn say_it_found_none(&mut self, file: FileKey, kind: PlaceKind, cx: &mut Context<EditorView>) {
        let goes_away = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(FOUND_NONE_SHOWS_FOR).await;
            view.update(cx, |view, cx| {
                view.language.found_none = None;
                cx.notify();
            })
            .ok();
        });
        self.language.found_none = Some(FoundNone {
            file,
            kind,
            _goes_away: goes_away,
        });
        cx.notify();
    }
}
