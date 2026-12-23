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
use tako_protocol::language_server::{FilePlace, LanguageServerHoverParams, ServerState};
use tako_terminal::address_to_open;

use super::labels;
use super::places::place_at;
use crate::editor::folders::SessionFolders;
use crate::editor::open_files::{FileKey, shown_path};
use crate::editor::view::EditorView;
use crate::parts::hover_card;

const FROM_THE_WORD: Pixels = px(6.);
const PRIORITY: usize = 150;

pub struct HoverCard {
    pub(super) file: FileKey,
    pub(super) word: Range<usize>,
    about: SharedString,
    defined_in: Option<SharedString>,
    caret: usize,
    scrolled_to: Point<Pixels>,
    drawn: Rc<Cell<Bounds<Pixels>>>,
}

pub struct Hooks {
    view: WeakEntity<EditorView>,
    file: FileKey,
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
            lsp.definition_provider = Some(hooks);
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
        let finding = self.view.update(cx, |view, cx| {
            text.word_range(offset)?;
            view.close_hover_card(cx);
            view.find_definitions(&self.file.path, text, offset, cx)
        });
        cx.spawn(async move |_| {
            let found = match finding {
                Ok(Some(finding)) => finding.await,
                _ => None,
            };
            let has_a_definition = found.is_some_and(|found| !found.is_empty());
            Ok(match has_a_definition {
                true => vec![only_for_the_underline()?],
                false => Vec::new(),
            })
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
        let is_covered = self.menu.is_some() || self.language.card.is_some();
        let answers = self.shown_server(cx).is_some_and(|server| {
            matches!(
                server.state,
                ServerState::Starting | ServerState::Running | ServerState::Stopped
            )
        });
        if is_shown_already || is_covered || !answers || !self.shows(file) {
            return None;
        }
        let definitions = self.find_definitions(&file.path, text, offset, cx)?;
        let link = self.language.links.get_mut(&file.path)?;
        let (sent, at) = (link.when_sent(), place_at(text, offset));
        let asked = Asked {
            file: file.clone(),
            word,
            edits_seen: link.sync.edits_seen(),
        };
        let folders = self.files.get(file)?.folders.clone();
        let connection = self.connection.clone();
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
            let first = places.and_then(|places| places.first().cloned());
            let defined_in = cx
                .background_spawn(async move { first.map(|first| path_of(&first, &folders)) })
                .await;
            view.update(cx, |view, cx| {
                view.show_hover_card(asked, about.into(), defined_in, cx)
            })
            .ok();
        }))
    }

    fn show_hover_card(
        &mut self,
        asked: Asked,
        about: SharedString,
        defined_in: Option<SharedString>,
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
        self.language.hover = Some(HoverCard {
            caret: state.cursor(),
            scrolled_to: state.scroll_offset(),
            file: asked.file,
            word: asked.word,
            about,
            defined_in,
            drawn: Rc::default(),
        });
        cx.notify();
    }

    pub(in crate::editor) fn close_hover_card(&mut self, cx: &mut Context<EditorView>) {
        if self.language.hover.take().is_some() {
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn hovered_file(&self) -> Option<SharedString> {
        self.language.hover.as_ref()?.defined_in.clone()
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
        let is_in_the_lower_half = word.center().y > window.viewport_size().height / 2.;
        let (anchor, corner) = if is_in_the_lower_half {
            let above = point(word.left(), word.top() - FROM_THE_WORD);
            (Anchor::BottomLeft, above)
        } else {
            let below = point(word.left(), word.bottom() + FROM_THE_WORD);
            (Anchor::TopLeft, below)
        };
        let start = card.word.start;
        let about = crate::markdown::markdown("hover-text", card.about.clone())
            .on_link_click(open_https_links);
        let go = card.defined_in.is_some().then(|| {
            hover_card::action("F12", labels::GO_TO_DEFINITION, cx)
                .debug_selector(|| "hover-go-to-definition".to_string())
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.go_to_the_definition_at(start, window, cx)
                }))
                .into_any_element()
        });
        let shown = hover_card::hover_card(about, card.defined_in.clone(), go, cx)
            .debug_selector(|| "hover-card".to_string())
            .occlude()
            .child(watch_the_mouse(word, card.drawn.clone(), cx));
        Some(
            deferred(
                anchored()
                    .position(corner)
                    .anchor(anchor)
                    .snap_to_window_with_margin(px(8.))
                    .child(shown),
            )
            .with_priority(PRIORITY)
            .into_any_element(),
        )
    }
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

fn open_https_links(address: &SharedString, click: &ClickEvent, _: &mut Window, cx: &mut App) {
    let opens_links = click.standard_click() || click.is_middle_click();
    let address = opens_links.then(|| address_to_open(address)).flatten();
    if let Some(address) = address.filter(|address| address.starts_with("https://")) {
        cx.open_url(&address);
    }
}
