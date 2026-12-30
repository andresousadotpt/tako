use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, StatefulInteractiveElement, Styled, canvas, deferred, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use super::labels;
use crate::editor::labels::SYMBOLS_IN_THE_FILE;
use crate::editor::open_files::OpenFile;
use crate::editor::view::EditorView;
use crate::parts::button::NamedButton;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 28.;
const TEXT_STARTS_AT: f32 = 16.;
const TREE_STARTS_AT: f32 = 14.;
const FROM_THE_ROW: f32 = 3.;
const PRIORITY: usize = 100;

impl EditorView {
    pub(in crate::editor) fn render_names_row(
        &self,
        file: &OpenFile,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        if !file.has_symbols() {
            return None;
        }
        let palette = cx.palette();
        let names = &file.symbols.around;
        let content = if names.is_empty() {
            div()
                .text_role(TextRole::Detail, cx)
                .child(SYMBOLS_IN_THE_FILE)
                .into_any_element()
        } else {
            path_of_names(names, cx).into_any_element()
        };
        let drawn = self.symbols_row.clone();
        let row = div()
            .id("symbols-row")
            .button_named(SYMBOLS_IN_THE_FILE)
            .debug_selector(|| "symbols-row".to_string())
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .h(px(HEIGHT))
            .px(px(TEXT_STARTS_AT))
            .border_b_1()
            .border_color(hsla(palette.border))
            .text_color(hsla(palette.muted))
            .cursor_pointer()
            .on_click(cx.listener(|view, _, window, cx| view.toggle_the_tree(window, cx)))
            .child(content)
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Small, cx)
                    .child(labels::KEYS),
            )
            .child(remember_where_it_is(drawn));
        let tree = self.symbol_tree.as_ref().map(|tree| {
            let below = div()
                .absolute()
                .top(px(HEIGHT + FROM_THE_ROW))
                .left(px(TREE_STARTS_AT))
                .right(px(TREE_STARTS_AT))
                .child(tree.view());
            deferred(below).with_priority(PRIORITY)
        });
        Some(
            div()
                .relative()
                .flex_none()
                .child(row)
                .children(tree)
                .into_any_element(),
        )
    }
}

fn path_of_names(names: &[SharedString], cx: &Context<EditorView>) -> impl IntoElement {
    let last = names.len() - 1;
    let parts = names.iter().enumerate().flat_map(|(index, name)| {
        let between = (index > 0).then(|| {
            Icon::new(IconName::ChevronRight)
                .flex_none()
                .size(px(10.))
                .into_any_element()
        });
        let is_last = index == last;
        let name = div().min_w_0().truncate().child(name.clone());
        let name = if is_last {
            name.text_color(hsla(cx.palette().text))
        } else {
            name
        };
        between.into_iter().chain([name.into_any_element()])
    });
    div()
        .debug_selector(|| "names-around-the-caret".to_string())
        .flex()
        .items_center()
        .min_w_0()
        .gap(px(4.))
        .text_role(TextRole::MonoSmall, cx)
        .children(parts)
}

fn remember_where_it_is(drawn: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    canvas(move |bounds, _, _| drawn.set(bounds), |_, (), _, _| {})
        .absolute()
        .inset_0()
}
