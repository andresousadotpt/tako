use std::ops::Range;

use gpui::accesskit::{Live, Node};
use gpui::{
    A11ySubtreeBuilder, AnyElement, App, Context, Div, Focusable, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px, uniform_list,
};

use super::OpenWord;
use super::place::{DocsGo, Place};
use super::rows::Rows;
use crate::editor::language_server::at_the_line::{Side, at_the_line_from};
use crate::editor::language_server::hover::open_https_links;
use crate::editor::view::EditorView;
use crate::markdown::markdown;
use crate::parts::completion_list::{
    GAP, completion_list, docs_beside_the_list, line_of_docs, name_row,
};
use crate::parts::scroll_bar::scroll_bar;

const SCROLL_BAR_WIDTH: Pixels = px(5.);

impl EditorView {
    pub(in crate::editor::language_server) fn side_of_the_names(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<Side> {
        let (open, word) = self.names_and_their_word(cx)?;
        Some(Place::at(word, window.viewport_size(), open.rows.len()).side)
    }

    pub(in crate::editor::language_server) fn render_names(
        &self,
        window: &Window,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let (open, word) = self.names_and_their_word(cx)?;
        let place = Place::at(word, window.viewport_size(), open.rows.len());
        let list = self.list_of_names(open, place, cx);
        let docs = docs_at(place, &open.rows, cx);
        let docs = docs.map(|docs| self.with_your_keys_in_the_text(docs, cx));
        let box_of_both = div().flex().gap(GAP);
        let box_of_both = match (place.docs_go, place.side) {
            (DocsGo::BesideTheList { .. }, Side::Below) => box_of_both.items_start(),
            (DocsGo::BesideTheList { .. }, Side::Above) => box_of_both.items_end(),
            (DocsGo::OnOneLine, Side::Below) => box_of_both.flex_col(),
            (DocsGo::OnOneLine, Side::Above) => box_of_both.flex_col_reverse(),
        };
        let shown = box_of_both
            .child(list)
            .children(docs)
            .on_mouse_down_out(cx.listener(|view, _, _, cx| view.close_the_names(cx)));
        Some(at_the_line_from(place.left, word, place.side, shown))
    }

    fn with_your_keys_in_the_text(&self, docs: Stateful<Div>, cx: &App) -> Stateful<Div> {
        let Some(file) = self.shown_file() else {
            return docs;
        };
        let text = file.text.focus_handle(cx);
        docs.on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.focus(&text, cx);
        })
    }

    fn list_of_names(
        &self,
        open: &OpenWord,
        place: Place,
        cx: &Context<EditorView>,
    ) -> impl IntoElement + use<> {
        let count = open.rows.len();
        let picked = open
            .rows
            .row(open.rows.picked())
            .map(|row| row.name.clone());
        let rows = uniform_list(
            "completion-rows",
            count,
            cx.processor(|view, shown: Range<usize>, _, cx| {
                shown.map(|index| view.name_at(index, cx)).collect()
            }),
        )
        .track_scroll(&open.scroll)
        .size_full();
        let scrolls = (count > place.rows)
            .then(|| scroll_bar("completion-scroll-bar", &open.scroll, SCROLL_BAR_WIDTH, cx));
        completion_list(rows, place.rows, place.width, cx)
            .id("completion-list")
            .debug_selector(|| "completion-list".to_string())
            .role(Role::ListBox)
            .a11y_synthetic_children(move |builder| say_the_picked(picked, builder))
            .occlude()
            .children(scrolls)
    }

    fn name_at(&self, index: usize, cx: &Context<EditorView>) -> AnyElement {
        let open = self.language.completion.open.as_ref();
        let Some(row) = open.and_then(|open| open.rows.row(index)) else {
            return div().into_any_element();
        };
        let (name, is_picked) = (row.name.clone(), row.is_picked);
        name_row(row, cx)
            .id(("completion-row", index))
            .debug_selector(move || format!("completion-row-{index}"))
            .role(Role::ListBoxOption)
            .aria_selected(is_picked)
            .aria_label(name)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.take_the_name(index, window, cx);
            }))
            .into_any_element()
    }
}

fn say_the_picked(name: Option<SharedString>, builder: &mut A11ySubtreeBuilder) {
    let Some(name) = name else {
        return;
    };
    let mut said = Node::new(Role::Status);
    said.set_live(Live::Assertive);
    said.set_value(name.to_string());
    builder.push_child(builder.synthetic_node_id("picked"), said);
}

fn keep_your_caret(_: &MouseDownEvent, window: &mut Window, _: &mut App) {
    window.prevent_default();
}

fn docs_at(place: Place, rows: &Rows, cx: &App) -> Option<Stateful<Div>> {
    let docs = rows.docs_of_the_picked()?;
    let code = docs.code.clone().map(SharedString::from);
    let text = rows.docs_in_markdown();
    let shown = match place.docs_go {
        DocsGo::BesideTheList { tallest } => (code.is_some() || text.is_some()).then(|| {
            let text = text.map(|text| {
                markdown("completion-docs-text", text)
                    .on_link_click(open_https_links)
                    .selectable(false)
            });
            docs_beside_the_list(code, text, place.width, tallest, cx)
        }),
        DocsGo::OnOneLine => rows
            .docs_on_one_line()
            .map(|line| line_of_docs(line.into(), place.width, cx)),
    };
    let picked = rows.picked();
    let name = rows.row(picked)?.name;
    Some(
        shown?
            .id(SharedString::from(format!("{picked} {name}")))
            .debug_selector(|| "completion-docs".to_string())
            .occlude()
            .capture_any_mouse_down(keep_your_caret),
    )
}
