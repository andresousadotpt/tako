use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use futures::FutureExt;
use futures::future::Shared;
use gpui::{Context, MouseButton, MouseDownEvent, Task, Window};
use gpui_component::Rope;
use gpui_component::input::{InputHitArea, RopeExt};
use tako_protocol::language_server::{FilePlace, LanguageServerPlacesParams, PlaceKind};

use super::places::place_at;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

const NO_DEFINITION_SHOWS_FOR: Duration = Duration::from_secs(3);

pub type FoundPlaces = Shared<Task<Option<Rc<[FilePlace]>>>>;

pub struct Lookup {
    word: Range<usize>,
    edits_seen: u64,
    places: FoundPlaces,
}

pub struct NoDefinition {
    pub(super) file: FileKey,
    _goes_away: Task<()>,
}

struct Asked {
    file: FileKey,
    caret: usize,
    edits_seen: u64,
}

impl Lookup {
    fn is_for(&self, word: &Range<usize>, edits_seen: u64) -> bool {
        let found_none = matches!(self.places.peek(), Some(None));
        &self.word == word && self.edits_seen == edits_seen && !found_none
    }
}

impl EditorView {
    pub(super) fn find_definitions(
        &mut self,
        path: &Path,
        text: &Rope,
        offset: usize,
        cx: &mut Context<EditorView>,
    ) -> Option<FoundPlaces> {
        let link = self.language.links.get_mut(path)?;
        let word = text.word_range(offset).unwrap_or(offset..offset);
        let edits_seen = link.sync.edits_seen();
        let known = link
            .lookup
            .as_ref()
            .filter(|lookup| lookup.is_for(&word, edits_seen));
        if let Some(lookup) = known {
            return Some(lookup.places.clone());
        }
        let (sent, at, path) = (link.when_sent(), place_at(text, offset), path.to_path_buf());
        let places = cx
            .spawn(async move |view, cx| {
                let version = sent.await.ok()?;
                let finding = view
                    .update(cx, |view, cx| {
                        let link = view.language.links.get(&path)?;
                        let is_same_text = link.sync.edits_seen() == edits_seen;
                        let params = LanguageServerPlacesParams {
                            path,
                            version,
                            at,
                            kind: PlaceKind::Definition,
                        };
                        is_same_text.then(|| {
                            view.connection
                                .update(cx, |connection, cx| connection.find_places(params, cx))
                        })
                    })
                    .ok()??;
                let found = finding.await.ok()?;
                (found.version == version).then(|| Rc::from(found.places))
            })
            .shared();
        link.lookup = Some(Lookup {
            word,
            edits_seen,
            places: places.clone(),
        });
        Some(places)
    }

    pub(in crate::editor) fn text_pressed(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.close_hover_card(cx);
        let asks_for_a_definition = event.button == MouseButton::Left
            && event.modifiers.secondary(cx)
            && !event.modifiers.alt
            && window.is_window_active();
        if !asks_for_a_definition || self.shown_link().is_none() {
            return;
        }
        let hit = self
            .shown_file()
            .and_then(|file| file.text.read(cx).hit_test(event.position));
        if let Some(InputHitArea::Text { offset, .. }) = hit.map(|hit| hit.area) {
            cx.stop_propagation();
            self.go_to_the_definition_at(offset, window, cx);
        }
    }

    pub(in crate::editor) fn go_to_definition(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let hovered = self.language.hover.as_ref().map(|card| card.word.start);
        let caret = self
            .shown_file()
            .map(|file| file.text.read(cx).cursor())
            .unwrap_or_default();
        self.go_to_the_definition_at(hovered.unwrap_or(caret), window, cx);
    }

    pub(super) fn go_to_the_definition_at(
        &mut self,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.close_hover_card(cx);
        let Some(file) = self.shown_file() else {
            return;
        };
        let (key, text, state) = (file.key.clone(), file.now(cx), file.text.clone());
        state.update(cx, |state, cx| {
            state.set_cursor_position(text.offset_to_position(offset), window, cx)
        });
        let Some(finding) = self.find_definitions(&key.path, &text, offset, cx) else {
            return;
        };
        let Some(link) = self.shown_link() else {
            return;
        };
        let asked = Asked {
            file: key,
            caret: offset,
            edits_seen: link.sync.edits_seen(),
        };
        cx.spawn_in(window, async move |view, cx| {
            let Some(found) = finding.await else {
                return;
            };
            view.update_in(cx, |view, window, cx| {
                if !view.still_asks(&asked, cx) {
                    return;
                }
                match found.first() {
                    Some(first) => view.open_place(first, window, cx),
                    None => view.say_no_definition(asked.file, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn still_asks(&self, asked: &Asked, cx: &gpui::App) -> bool {
        let is_same_text = self
            .shown_link()
            .is_some_and(|link| link.sync.edits_seen() == asked.edits_seen);
        let is_same_place = self
            .shown_file()
            .is_some_and(|file| file.text.read(cx).cursor() == asked.caret);
        is_same_text && is_same_place && self.shows(&asked.file)
    }

    fn say_no_definition(&mut self, file: FileKey, cx: &mut Context<EditorView>) {
        let goes_away = cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(NO_DEFINITION_SHOWS_FOR)
                .await;
            view.update(cx, |view, cx| {
                view.language.no_definition = None;
                cx.notify();
            })
            .ok();
        });
        self.language.no_definition = Some(NoDefinition {
            file,
            _goes_away: goes_away,
        });
        cx.notify();
    }
}
