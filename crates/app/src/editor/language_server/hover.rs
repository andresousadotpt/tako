use std::cell::Cell;
use std::fs;
use std::ops::Range;
use std::rc::Rc;

use editor_lsp_types::{Hover, LocationLink, Range as ShownRange};
use futures::future::join;
use gpui::{
    Anchor, AnyElement, App, AppContext, Bounds, ClickEvent, Context, Entity, InteractiveElement,
    IntoElement, MouseMoveEvent, ParentElement, Pixels, Point, SharedString,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, anchored, canvas, deferred,
    point, px,
};
use gpui_component::Rope;
use gpui_component::input::{DefinitionProvider, EditorState, HoverProvider, RopeExt};
use tako_protocol::language_server::{FilePlace, LanguageServerHoverParams, PlaceKind};
use tako_terminal::address_to_open;

use super::go_to::{Wanted, is_the_place};
use super::labels;
use super::lookup::AskedBy;
use super::places::place_at;
use crate::editor::folders::SessionFolders;
use crate::editor::labels::{FIND_USES, GO_TO_DEFINITION};
use crate::editor::open_files::{FileKey, shown_path};
use crate::editor::view::EditorView;
use crate::parts::hover_card;

const FROM_THE_WORD: Pixels = px(6.);
const PRIORITY: usize = 150;

pub struct HoverCard {
    pub(super) file: FileKey,
    pub(super) word: Range<usize>,
    about: About,
    uses: usize,
    _counts_the_uses: Task<()>,
    caret: usize,
    scrolled_to: Point<Pixels>,
    drawn: Rc<Cell<Bounds<Pixels>>>,
}

struct About {
    text: SharedString,
    defined_in: Option<SharedString>,
    is_the_definition: bool,
}

pub struct Hooks {
    pub(super) view: WeakEntity<EditorView>,
    pub(super) file: FileKey,
}

struct Asked {
    file: FileKey,
    word: Range<usize>,
    edits_seen: u64,
}

impl Hooks {
    pub fn fill(text: &Entity<EditorState>, file: &FileKey, cx: &mut Context<EditorView>) {
        let hooks = Rc::new(Hooks {
            view: cx.weak_entity(),
            file: file.clone(),
        });
        text.update(cx, |state, _| {
            let lsp = state.lsp_mut();
            lsp.hover_provider = Some(hooks.clone());
            lsp.definition_provider = Some(hooks.clone());
            lsp.inlay_hint_provider = Some(hooks.clone());
            lsp.semantic_tokens_provider = Some(hooks);
            lsp.show_document = Some(Rc::new(|_, _, _| true));
        });
    }
}

impl HoverProvider for Hooks {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<gpui::Result<Option<Hover>>> {
        let mouse = window.mouse_position();
        let showing = self.view.update(cx, |view, cx| {
            view.hover_over(&self.file, text, offset, mouse, cx)
        });
        cx.spawn(async move |_| {
            if let Ok(Some(showing)) = showing {
                showing.await;
            }
            Ok(None)
        })
    }
}

impl DefinitionProvider for Hooks {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<gpui::Result<Vec<LocationLink>>> {
        let view = self.view.upgrade();
        let answers = view.is_some_and(|view| view.read(cx).a_server_answers(cx));
        if text.word_range(offset).is_none() || !answers {
            return Task::ready(Ok(Vec::new()));
        }
        let (view, path, text) = (self.view.clone(), self.file.path.clone(), text.clone());
        cx.spawn(async move |cx| {
            view.update(cx, |view, cx| view.close_hover_card(cx))?;
            for kind in [PlaceKind::Definition, PlaceKind::Uses] {
                let by = AskedBy::TheMouse;
                let finding = view.update(cx, |view, cx| {
                    view.find_places(kind, by, &path, &text, offset, cx)
                })?;
                let Some(finding) = finding else {
                    break;
                };
                if finding.await.is_some_and(|found| found.total > 0) {
                    return Ok(vec![only_for_the_underline()?]);
                }
            }
            Ok(Vec::new())
        })
    }
}

fn only_for_the_underline() -> gpui::Result<LocationLink> {
    Ok(LocationLink {
        origin_selection_range: None,
        target_uri: "tako:definition".parse()?,
        target_range: ShownRange::default(),
        target_selection_range: ShownRange::default(),
    })
}

impl HoverCard {
    fn place(&self) -> Option<String> {
        let used_in = (self.uses > 0).then(|| labels::used_in(self.uses));
        let place = [
            self.about.defined_in.as_ref().map(ToString::to_string),
            used_in,
        ];
        let place: Vec<String> = place.into_iter().flatten().collect();
        (!place.is_empty()).then(|| place.join(" · "))
    }

    fn is_under(&self, mouse: Point<Pixels>) -> bool {
        self.drawn.get().contains(&mouse)
    }
}

impl EditorView {
    fn hover_over(
        &mut self,
        file: &FileKey,
        text: &Rope,
        offset: usize,
        mouse: Point<Pixels>,
        cx: &mut Context<EditorView>,
    ) -> Option<Task<()>> {
        let word = text.word_range(offset)?;
        let is_shown_already = self
            .language
            .hover
            .as_ref()
            .is_some_and(|card| card.word == word || card.is_under(mouse));
        let is_covered = self.menu.is_some()
            || self.language.card.is_some()
            || self.shows_a_problem_card()
            || self.language.signature.is_some()
            || self.language.reason.is_some()
            || self.names_show(cx);
        if is_shown_already || is_covered || !self.a_server_answers(cx) || !self.shows(file) {
            return None;
        }
        let (kind, by) = (PlaceKind::Definition, AskedBy::TheMouse);
        let definitions = self.find_places(kind, by, &file.path, text, offset, cx)?;
        let link = self.language.links.get_mut(&file.path)?;
        let (sent, at) = (link.when_sent(), place_at(text, offset));
        let asked = Asked {
            file: file.clone(),
            word,
            edits_seen: link.sync.edits_seen(),
        };
        let folders = self.files.get(file)?.folders.clone();
        let connection = self.connection.clone();
        let word_starts_at = place_at(text, asked.word.start);
        let text = text.clone();
        Some(cx.spawn(async move |view, cx| {
            let Ok(version) = sent.await else {
                return;
            };
            let params = LanguageServerHoverParams {
                path: asked.file.path.clone(),
                version,
                at,
            };
            let asking = connection.update(cx, |connection, cx| connection.hover(params, cx));
            let (hover, places) = join(asking, definitions).await;
            let about = hover
                .ok()
                .filter(|hover| hover.version == version)
                .and_then(|hover| hover.text)
                .filter(|about| !about.trim().is_empty());
            let Some(about) = about else {
                return;
            };
            let is_the_definition = places.as_ref().is_some_and(|found| {
                let mut places = found.places.iter();
                places.any(|place| is_the_place(place, &asked.file.path, word_starts_at))
            });
            let first = places.and_then(|found| found.places.first().cloned());
            let defined_in = cx
                .background_spawn(async move { first.map(|first| path_of(&first, &folders)) })
                .await;
            view.update(cx, |view, cx| {
                let about = About {
                    text: about.into(),
                    defined_in,
                    is_the_definition,
                };
                view.show_hover_card(asked, about, &text, cx)
            })
            .ok();
        }))
    }

    fn show_hover_card(
        &mut self,
        asked: Asked,
        about: About,
        text: &Rope,
        cx: &mut Context<EditorView>,
    ) {
        let is_same_text = self
            .shown_link()
            .is_some_and(|link| link.sync.edits_seen() == asked.edits_seen);
        let Some(file) = self
            .shown_file()
            .filter(|file| is_same_text && file.key == asked.file)
        else {
            return;
        };
        let state = file.text.read(cx);
        let (caret, scrolled_to) = (state.cursor(), state.scroll_offset());
        let counts_the_uses = self.count_the_uses(&asked, text, cx);
        self.language.hover = Some(HoverCard {
            uses: 0,
            _counts_the_uses: counts_the_uses,
            caret,
            scrolled_to,
            file: asked.file,
            word: asked.word,
            about,
            drawn: Rc::default(),
        });
        cx.notify();
    }

    fn count_the_uses(
        &mut self,
        asked: &Asked,
        text: &Rope,
        cx: &mut Context<EditorView>,
    ) -> Task<()> {
        let (kind, by) = (PlaceKind::Uses, AskedBy::TheMouse);
        let (path, offset) = (&asked.file.path, asked.word.start);
        let Some(finding) = self.find_places(kind, by, path, text, offset, cx) else {
            return Task::ready(());
        };
        cx.spawn(async move |view, cx| {
            let Some(found) = finding.await else {
                return;
            };
            view.update(cx, |view, cx| {
                if let Some(card) = view.language.hover.as_mut() {
                    card.uses = found.total;
                    cx.notify();
                }
            })
            .ok();
        })
    }

    pub(in crate::editor) fn close_hover_card(&mut self, cx: &mut Context<EditorView>) {
        if self.language.hover.take().is_some() {
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn hovered_file(&self) -> Option<SharedString> {
        self.language.hover.as_ref()?.about.defined_in.clone()
    }

    #[cfg(test)]
    pub fn hover_card_place(&self) -> Option<String> {
        self.language.hover.as_ref()?.place()
    }

    pub(super) fn hover_card_still_fits(&self, card: &HoverCard, cx: &App) -> bool {
        self.shows(&card.file)
            && self.shown_file().is_some_and(|file| {
                let state = file.text.read(cx);
                state.cursor() == card.caret && state.scroll_offset() == card.scrolled_to
            })
    }

    pub(in crate::editor) fn render_hover_card(
        &self,
        window: &Window,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let card = self.language.hover.as_ref()?;
        let file = self.shown_file().filter(|file| file.key == card.file)?;
        let word = file.text.read(cx).range_to_bounds(&card.word)?;
        let start = card.word.start;
        let about = crate::markdown::markdown("hover-text", card.about.text.clone())
            .on_link_click(open_https_links);
        let go = |wanted: Wanted| {
            cx.listener(move |view, _: &ClickEvent, window, cx| {
                view.go_to(wanted, start, window, cx)
            })
        };
        let place = card.place();
        let goes_to_the_definition =
            card.about.defined_in.is_some() && !card.about.is_the_definition;
        let go_to_definition = goes_to_the_definition.then(|| {
            hover_card::main_action("F12", GO_TO_DEFINITION, cx)
                .debug_selector(|| "hover-go-to-definition".to_string())
                .on_click(go(Wanted::DefinitionOrUses))
        });
        let find_uses = place.is_some().then(|| {
            hover_card::other_action("⇧F12", FIND_USES, cx)
                .debug_selector(|| "hover-find-uses".to_string())
                .on_click(go(Wanted::Only(PlaceKind::Uses)))
        });
        let actions = go_to_definition.into_iter().chain(find_uses).collect();
        let shown = hover_card::hover_card(about, place.map(SharedString::from), actions, cx)
            .debug_selector(|| "hover-card".to_string())
            .occlude()
            .child(watch_the_mouse(word, card.drawn.clone(), cx));
        Some(beside(word, FROM_THE_WORD, shown, window))
    }
}

pub(super) fn beside(
    text: Bounds<Pixels>,
    gap: Pixels,
    card: impl IntoElement,
    window: &Window,
) -> AnyElement {
    let is_in_the_lower_half = text.center().y > window.viewport_size().height / 2.;
    let (anchor, corner) = if is_in_the_lower_half {
        let above = point(text.left(), text.top() - gap);
        (Anchor::BottomLeft, above)
    } else {
        let below = point(text.left(), text.bottom() + gap);
        (Anchor::TopLeft, below)
    };
    let card = anchored()
        .position(corner)
        .anchor(anchor)
        .snap_to_window_with_margin(px(8.))
        .child(card);
    deferred(card).with_priority(PRIORITY).into_any_element()
}

fn watch_the_mouse(
    word: Bounds<Pixels>,
    drawn: Rc<Cell<Bounds<Pixels>>>,
    cx: &Context<EditorView>,
) -> impl IntoElement {
    let view = cx.weak_entity();
    canvas(
        move |bounds, _, _| drawn.set(bounds),
        move |bounds, (), window, _| {
            let near = bounds.union(&word);
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase.capture() && !near.contains(&event.position) {
                    view.update(cx, |view, cx| view.close_hover_card(cx)).ok();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

fn path_of(place: &FilePlace, folders: &SessionFolders) -> SharedString {
    let path = fs::canonicalize(&place.path).unwrap_or_else(|_| place.path.clone());
    shown_path(folders.place_of(&path).as_ref(), &path)
}

pub(super) fn open_https_links(
    address: &SharedString,
    click: &ClickEvent,
    _: &mut Window,
    cx: &mut App,
) {
    let opens_links = click.standard_click() || click.is_middle_click();
    let address = opens_links.then(|| address_to_open(address)).flatten();
    if let Some(address) = address.filter(|address| address.starts_with("https://")) {
        cx.open_url(&address);
    }
}
