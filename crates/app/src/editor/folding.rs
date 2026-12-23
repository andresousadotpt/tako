use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    WeakEntity, Window, div, px,
};
use gpui_component::input::{EditorState, FoldRange, GutterColumn, RopeExt};

use crate::editor::view::EditorView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const GAP_BEFORE_THE_TEXT: f32 = 2.;
const GAP_AFTER_THE_LINE_NUMBER: f32 = 8.;

#[derive(IntoElement)]
struct HiddenLines {
    text: WeakEntity<EditorState>,
    line: usize,
}

pub fn say_how_many_lines_are_hidden(text: &Entity<EditorState>, cx: &mut impl AppContext) {
    let state = text.downgrade();
    text.update(cx, |text, cx| {
        let hidden_lines = move |line| {
            let text = state.clone();
            HiddenLines { text, line }.into_any_element()
        };
        text.set_fold_placeholder_renderer(Some(Rc::new(hidden_lines)), cx);
    });
}

pub fn put_the_arrows_next_to_the_text(text: &Entity<EditorState>, cx: &mut impl AppContext) {
    text.update(cx, |text, cx| {
        text.set_gutter_order([GutterColumn::FoldIcons, GutterColumn::Decorations], cx);
        text.set_gutter_decorations_width(px(GAP_AFTER_THE_LINE_NUMBER), cx);
        text.create_gutter_decorations_collection(Vec::new(), cx);
    });
}

impl RenderOnce for HiddenLines {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let folded = self.text.upgrade().and_then(|text| {
            let text = text.read(cx);
            let folded = text.display_map().folded_ranges().iter();
            folded
                .copied()
                .find(|folded| folded.start_line == self.line)
        });
        let palette = cx.palette();
        div()
            .ml(px(9.))
            .px(px(6.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(hsla(palette.fill))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.label))
            .children(folded.map(lines_hidden_by))
    }
}

fn lines_hidden_by(folded: FoldRange) -> SharedString {
    match folded.end_line.saturating_sub(folded.start_line + 1) {
        1 => "··· 1 line".into(),
        lines => format!("··· {lines} lines").into(),
    }
}

fn innermost(ranges: impl Iterator<Item = FoldRange>, line: usize) -> Option<FoldRange> {
    ranges
        .filter(|range| range.start_line <= line && line <= range.end_line)
        .max_by_key(|range| range.start_line)
}

fn block_to_fold(text: &EditorState) -> Option<FoldRange> {
    let folds = text.display_map();
    let blocks = text.fold_candidates().iter().copied();
    innermost(
        blocks.filter(|block| !folds.is_folded_at(block.start_line)),
        text.cursor_position().line as usize,
    )
}

fn block_to_unfold(text: &EditorState) -> Option<FoldRange> {
    innermost(
        text.display_map().folded_ranges().iter().copied(),
        text.cursor_position().line as usize,
    )
}

impl EditorView {
    pub fn can_fold(&self, cx: &App) -> bool {
        let file = self.shown_file();
        file.is_some_and(|file| block_to_fold(file.text.read(cx)).is_some())
    }

    pub fn can_unfold(&self, cx: &App) -> bool {
        let file = self.shown_file();
        file.is_some_and(|file| block_to_unfold(file.text.read(cx)).is_some())
    }

    pub fn fold_here(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(text) = self.shown_file().map(|file| file.text.clone()) else {
            return;
        };
        text.update(cx, |text, cx| {
            let Some(block) = block_to_fold(text) else {
                return;
            };
            let line = text.cursor_position().line as usize;
            if block.start_line < line && line < block.end_line {
                let end = text.text().line_len(block.start_line);
                let start = text.text().line_start_offset(block.start_line);
                let end_of_the_first_line = text.text().offset_to_position(start + end);
                text.set_cursor_position(end_of_the_first_line, window, cx);
            }
            text.set_folded(block.start_line, true, cx);
        });
    }

    pub fn unfold_here(&mut self, cx: &mut Context<EditorView>) {
        if let Some(text) = self.shown_file().map(|file| file.text.clone()) {
            text.update(cx, |text, cx| {
                if let Some(block) = block_to_unfold(text) {
                    text.set_folded(block.start_line, false, cx);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(start_line: usize, end_line: usize) -> FoldRange {
        FoldRange {
            start_line,
            end_line,
        }
    }

    #[test]
    fn a_folded_block_says_how_many_lines_it_hides() {
        assert_eq!(lines_hidden_by(block(3, 5)), "··· 1 line");
        assert_eq!(lines_hidden_by(block(18, 23)), "··· 4 lines");
    }

    #[test]
    fn the_innermost_block_around_the_line_wins() {
        let blocks = [block(0, 9), block(2, 6), block(3, 4), block(7, 8)];
        let found = |line| innermost(blocks.into_iter(), line).map(|block| block.start_line);
        assert_eq!(found(3), Some(3));
        assert_eq!(found(5), Some(2));
        assert_eq!(found(6), Some(2));
        assert_eq!(found(9), Some(0));
        assert_eq!(found(10), None);
    }
}
