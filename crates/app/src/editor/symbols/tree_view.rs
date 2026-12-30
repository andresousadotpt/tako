use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, EventEmitter, Focusable,
    InteractiveElement, IntoElement, KeyBinding, MouseDownEvent, ParentElement, Pixels, Render,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Subscription,
    UniformListScrollHandle, Window, actions, div, px, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use tako_protocol::language_server::{FileSymbol, ServerState, TextPlace};
use tako_protocol::repo_or_folder::RepoOrFolder;

use super::around::indexes_around;
use super::labels;
use super::rows::{Closed, Row, first_match, rows};
use crate::editor::language_server::places::position_of;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;
use crate::parts::button::NamedButton;
use crate::parts::scroll_bar::scroll_bar;
use crate::parts::tree::{self as part, TreeRow};
use crate::theme::type_scale::{TextRole, TextRoleExt};

actions!(
    symbol_tree,
    [SelectPrevious, SelectNext, PickSymbol, CloseTree]
);

const KEY_CONTEXT: &str = "SymbolTree";
const FIELD_CONTEXT: Option<&str> = Some("SymbolTree > Input");
const SCROLL_BAR_WIDTH: Pixels = px(5.);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, FIELD_CONTEXT),
        KeyBinding::new("down", SelectNext, FIELD_CONTEXT),
        KeyBinding::new("enter", PickSymbol, FIELD_CONTEXT),
        KeyBinding::new("escape", CloseTree, FIELD_CONTEXT),
    ]);
}

enum TreeEvent {
    GoTo(TextPlace),
    Close,
}

#[derive(Default, Clone)]
struct Content {
    own: RepoOrFolder,
    symbols: Rc<Vec<FileSymbol>>,
    is_listed: bool,
    only_passes_on_names: bool,
    footer: Option<SharedString>,
}

pub struct SymbolTree {
    field: Entity<InputState>,
    content: Content,
    caret: TextPlace,
    closed: Closed,
    rows: Vec<Row>,
    picked: usize,
    scroll: UniformListScrollHandle,
    row_above: Rc<Cell<Bounds<Pixels>>>,
    _typing: Subscription,
}

pub struct OpenTree {
    pub(in crate::editor) file: FileKey,
    view: Entity<SymbolTree>,
    _events: Subscription,
}

impl OpenTree {
    pub(super) fn view(&self) -> Entity<SymbolTree> {
        self.view.clone()
    }
}

impl EventEmitter<TreeEvent> for SymbolTree {}

impl SymbolTree {
    fn new(
        content: Content,
        caret: TextPlace,
        row_above: Rc<Cell<Bounds<Pixels>>>,
        window: &mut Window,
        cx: &mut Context<SymbolTree>,
    ) -> SymbolTree {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(labels::FILTER));
        let typing = cx.subscribe(&field, |tree, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                tree.filter_changed(cx);
            }
        });
        let mut tree = SymbolTree {
            field,
            content: Content::default(),
            caret,
            closed: Closed::new(),
            rows: Vec::new(),
            picked: 0,
            scroll: UniformListScrollHandle::new(),
            row_above,
            _typing: typing,
        };
        tree.fill(content, cx);
        tree
    }

    fn filter(&self, cx: &App) -> SharedString {
        self.field.read(cx).value().trim().to_string().into()
    }

    fn fill(&mut self, content: Content, cx: &mut Context<SymbolTree>) {
        let is_another_list = !Rc::ptr_eq(&self.content.symbols, &content.symbols);
        self.content = content;
        if is_another_list {
            self.closed.clear();
            self.pick_the_best_row(cx);
        }
        cx.notify();
    }

    fn filter_changed(&mut self, cx: &mut Context<SymbolTree>) {
        self.pick_the_best_row(cx);
        cx.notify();
    }

    fn pick_the_best_row(&mut self, cx: &App) {
        let filter = self.filter(cx);
        self.rows = rows(&self.content.symbols, &filter, &self.closed);
        let best = if filter.is_empty() {
            let around = indexes_around(&self.content.symbols, self.caret);
            let row = self.rows.iter().position(|row| row.path == around);
            row.unwrap_or_default()
        } else {
            first_match(&self.rows)
        };
        self.pick(best);
    }

    fn pick(&mut self, row: usize) {
        self.picked = row.min(self.rows.len().saturating_sub(1));
        self.scroll
            .scroll_to_item(self.picked, ScrollStrategy::Nearest);
    }

    fn move_by(&mut self, step: isize, cx: &mut Context<SymbolTree>) {
        self.pick(self.picked.saturating_add_signed(step));
        cx.notify();
    }

    fn go_to_the_picked_symbol(&self, cx: &mut Context<SymbolTree>) {
        if let Some(row) = self.rows.get(self.picked) {
            cx.emit(TreeEvent::GoTo(row.at));
        }
    }

    fn open_or_close(&mut self, index: usize, cx: &mut Context<SymbolTree>) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let path = row.path.clone();
        if !self.closed.remove(&path) {
            self.closed.insert(path);
        }
        self.rows = rows(&self.content.symbols, &self.filter(cx), &self.closed);
        self.pick(index);
        cx.notify();
    }

    fn pressed_outside(&self, event: &MouseDownEvent, cx: &mut Context<SymbolTree>) {
        if !self.row_above.get().contains(&event.position) {
            cx.emit(TreeEvent::Close);
        }
    }

    fn row(&self, index: usize, cx: &Context<SymbolTree>) -> AnyElement {
        let Some(row) = self.rows.get(index) else {
            return div().into_any_element();
        };
        let can_close = self.filter(cx).is_empty();
        let chevron = row.is_open.map(|is_open| {
            let chevron = part::chevron(("symbol-chevron", index).into(), is_open, cx)
                .debug_selector(move || format!("symbol-chevron-{index}"));
            if !can_close {
                return chevron;
            }
            chevron.on_click(cx.listener(move |tree, _, _, cx| {
                cx.stop_propagation();
                tree.open_or_close(index, cx);
            }))
        });
        let shown = TreeRow {
            level: row.path.len() - 1,
            name: row.name.clone().into(),
            lit: row.lit.clone(),
            word: labels::word_for(row.kind),
            is_picked: self.picked == index,
        };
        let at = row.at;
        part::tree_row(shown, chevron, cx)
            .id(("symbol-row", index))
            .button_named(row.name.clone())
            .debug_selector(move || format!("symbol-row-{index}"))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(TreeEvent::GoTo(at))))
            .into_any_element()
    }

    fn body(&self, cx: &Context<SymbolTree>) -> Option<AnyElement> {
        if !self.rows.is_empty() {
            let count = self.rows.len();
            let list = uniform_list(
                "symbol-rows",
                count,
                cx.processor(|tree, shown: Range<usize>, _, cx| {
                    shown.map(|index| tree.row(index, cx)).collect()
                }),
            )
            .track_scroll(&self.scroll)
            .size_full();
            let scrolls = part::does_scroll(count)
                .then(|| scroll_bar("symbols-scroll-bar", &self.scroll, SCROLL_BAR_WIDTH, cx));
            let rows = part::rows_box(list, count).children(scrolls);
            return Some(rows.into_any_element());
        }
        if !self.content.symbols.is_empty() {
            let title = labels::no_name_matches(&self.filter(cx));
            let detail = labels::repo_search_looks_further(self.content.own);
            return Some(part::message(title, Some(detail), cx).into_any_element());
        }
        self.content.is_listed.then(|| {
            let detail = self
                .content
                .only_passes_on_names
                .then(|| labels::ONLY_PASSES_ON_NAMES.into());
            part::message(labels::NO_SYMBOLS.into(), detail, cx).into_any_element()
        })
    }
}

impl Focusable for SymbolTree {
    fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Render for SymbolTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SymbolTree>) -> impl IntoElement {
        let field = Input::new(&self.field)
            .appearance(false)
            .p_0()
            .text_role(TextRole::Body, cx);
        let footer = self.content.footer.clone();
        part::tree_box(cx)
            .id("symbol-tree")
            .debug_selector(|| "symbol-tree".to_string())
            .key_context(KEY_CONTEXT)
            .occlude()
            .on_mouse_down_out(cx.listener(|tree, event, _, cx| tree.pressed_outside(event, cx)))
            .on_action(cx.listener(|tree, _: &SelectPrevious, _, cx| tree.move_by(-1, cx)))
            .on_action(cx.listener(|tree, _: &SelectNext, _, cx| tree.move_by(1, cx)))
            .on_action(cx.listener(|tree, _: &PickSymbol, _, cx| tree.go_to_the_picked_symbol(cx)))
            .on_action(cx.listener(|_, _: &CloseTree, _, cx| cx.emit(TreeEvent::Close)))
            .child(part::field_box(field, cx))
            .children(self.body(cx))
            .children(footer.map(|footer| part::footer(footer, cx)))
    }
}

impl EditorView {
    pub fn toggle_the_tree(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if self.symbol_tree.is_some() {
            self.close_the_tree(window, cx);
        } else {
            self.open_the_tree(window, cx);
        }
    }

    pub fn open_the_tree(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file().filter(|file| file.has_symbols()) else {
            return;
        };
        let (key, caret) = (file.key.clone(), file.caret_place(cx));
        let content = self.tree_content(cx);
        self.close_hover_card(cx);
        let row_above = self.symbols_row.clone();
        let view = cx.new(|cx| SymbolTree::new(content, caret, row_above, window, cx));
        let events = cx.subscribe_in(&view, window, |view, _, event, window, cx| match event {
            TreeEvent::GoTo(at) => view.go_to_a_symbol(*at, window, cx),
            TreeEvent::Close => view.close_the_tree(window, cx),
        });
        view.focus_handle(cx).focus(window, cx);
        self.symbol_tree = Some(OpenTree {
            file: key,
            view,
            _events: events,
        });
        cx.notify();
    }

    fn close_the_tree(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if self.symbol_tree.take().is_some() {
            self.focus_the_text(window, cx);
            cx.notify();
        }
    }

    pub(in crate::editor) fn fill_the_tree(&mut self, cx: &mut Context<EditorView>) {
        if let Some(tree) = &self.symbol_tree {
            let (view, content) = (tree.view(), self.tree_content(cx));
            view.update(cx, |tree, cx| tree.fill(content, cx));
        }
    }

    fn tree_content(&self, cx: &App) -> Content {
        let listed = self
            .shown_file()
            .and_then(|file| file.symbols.listed.as_ref());
        let is_flat = listed.is_none_or(|listed| listed.from == super::From::TheSyntax);
        let reads_the_repo = self
            .shown_server(cx)
            .filter(|server| is_flat && server.state == ServerState::Starting);
        Content {
            own: self.shown_repo_or_folder(),
            symbols: listed
                .map(|listed| listed.symbols.clone())
                .unwrap_or_default(),
            is_listed: listed.is_some(),
            only_passes_on_names: listed.is_some_and(|listed| listed.only_passes_on_names),
            footer: reads_the_repo.map(|server| {
                labels::the_tree_shows_later(server.language, self.shown_repo_or_folder())
            }),
        }
    }

    fn go_to_a_symbol(&mut self, at: TextPlace, window: &mut Window, cx: &mut Context<EditorView>) {
        self.symbol_tree = None;
        if let Some(text) = self.shown_file().map(|file| file.text.clone()) {
            text.update(cx, |state, cx| {
                let position = position_of(state.text(), at);
                state.unfold_at(position, cx);
                state.set_cursor_position(position, window, cx);
            });
        }
        self.focus_the_text(window, cx);
        cx.notify();
    }

    #[cfg(test)]
    pub fn tree_text(&self, cx: &App) -> Option<Vec<String>> {
        let tree = self.symbol_tree.as_ref()?.view.read(cx);
        let rows = tree.rows.iter().enumerate().map(|(index, row)| {
            let mark = if tree.picked == index { "> " } else { "  " };
            let indent = "  ".repeat(row.path.len() - 1);
            format!("{mark}{indent}{} {}", row.name, labels::word_for(row.kind))
        });
        let footer = tree.content.footer.iter().map(ToString::to_string);
        Some(rows.chain(footer).collect())
    }
}
