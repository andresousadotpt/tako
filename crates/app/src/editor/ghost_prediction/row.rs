use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, InteractiveElement, IntoElement, ParentElement,
    Pixels, Role, StatefulInteractiveElement, Styled, canvas, div, point, px, size,
};
use gpui_component::input::{RopeExt, Spacer, SpacerProvider};

use super::your_line::indent_of;
use crate::editor::view::{EditorView, ROW_HEIGHT};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const GAP: Pixels = px(12.);
const FROM_THE_EDGE: Pixels = px(14.);
const CHIP_HEIGHT: Pixels = px(18.);
const CHIP: &str = "ghost-prediction-chip";

pub struct RowUnder(pub Rc<Cell<usize>>);

impl SpacerProvider for RowUnder {
    fn spacers(&self, lines: Range<usize>, _: &App) -> Vec<Spacer> {
        let line = self.0.get();
        let is_there = lines.contains(&line);
        is_there
            .then(|| Spacer::below(line, 1))
            .into_iter()
            .collect()
    }
}

impl EditorView {
    pub(in crate::editor) fn render_the_ghost(
        &self,
        cx: &Context<EditorView>,
    ) -> Option<impl IntoElement + use<>> {
        self.ghost.shown.as_ref()?;
        let view = cx.entity();
        let after_the_text_is_laid_out = canvas(
            move |text: Bounds<Pixels>, window, cx| {
                let (at, mut row) = view.update(cx, |view, cx| view.ghost_row(text, cx))?;
                window.with_content_mask(Some(ContentMask { bounds: text }), |window| {
                    row.prepaint_as_root(at.origin, at.size.into(), window, cx);
                });
                Some(row)
            },
            |text, row: Option<AnyElement>, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds: text }), |window| {
                    if let Some(mut row) = row {
                        row.paint(window, cx);
                    }
                });
            },
        );
        Some(after_the_text_is_laid_out.absolute().inset_0())
    }

    fn ghost_row(
        &self,
        text: Bounds<Pixels>,
        cx: &Context<EditorView>,
    ) -> Option<(Bounds<Pixels>, AnyElement)> {
        let ghost = self.ghost.shown.as_ref()?;
        let state = ghost.editor.read(cx);
        let line = ghost.line.get();
        let start = state.text().line_start_offset(line) + indent_of(&ghost.yours).len();
        let left = state.range_to_bounds(&(start..start))?.left();
        let top = state.row_bounds(line)?.bottom();
        let width = (text.right() - FROM_THE_EDGE - left).max(px(0.));
        let place = Bounds::new(point(left, top), size(width, px(ROW_HEIGHT)));
        let palette = cx.palette();
        let theirs = (!ghost.is_the_same()).then(|| {
            div()
                .debug_selector(|| "ghost-prediction".to_string())
                .min_w_0()
                .truncate()
                .text_role(TextRole::Mono, cx)
                .italic()
                .text_color(hsla(palette.muted))
                .child(ghost.text.trim_start().to_string())
        });
        let chip = div()
            .id(CHIP)
            .debug_selector(|| CHIP.to_string())
            .flex()
            .flex_none()
            .items_center()
            .h(CHIP_HEIGHT)
            .px(px(8.))
            .rounded(px(4.))
            .bg(hsla(palette.border))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.text_soft))
            .child(self.chip_of(ghost, cx));
        let chip = if ghost.is_the_same() {
            chip
        } else {
            chip.role(Role::Button)
                .occlude()
                .cursor_pointer()
                .on_click(cx.listener(|view, _, window, cx| {
                    view.take_the_line(window, cx);
                }))
        };
        let row = div()
            .flex()
            .items_center()
            .size_full()
            .gap(GAP)
            .children(theirs)
            .child(chip);
        Some((place, row.into_any_element()))
    }
}
