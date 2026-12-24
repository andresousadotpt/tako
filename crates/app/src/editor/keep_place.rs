use gpui::{Context, Entity, Window};
use gpui_component::input::EditorState;

use crate::editor::view::{EditorView, ROW_HEIGHT};

pub struct Moved<O, L> {
    pub offset: O,
    pub line: L,
}

pub fn change_and_keep_the_place(
    text: &Entity<EditorState>,
    moved: &Moved<impl Fn(usize) -> usize, impl Fn(usize) -> usize>,
    change: impl FnOnce(&mut EditorState, &mut Window, &mut Context<EditorState>),
    window: &mut Window,
    cx: &mut Context<EditorView>,
) {
    let row_height = f64::from(ROW_HEIGHT);
    text.update(cx, |state, cx| {
        let carets = state.selections().into_iter().map(|(range, reversed)| {
            let (start, end) = ((moved.offset)(range.start), (moved.offset)(range.end));
            (start..end.max(start), reversed)
        });
        let carets = carets.collect();
        let scrolled = state.scroll_y_f64();
        let top_row = (-scrolled / row_height) as usize;
        let top_line = state.display_map().display_row_to_buffer_line(top_row);
        let old_row = state.display_map().buffer_line_to_display_row(top_line);
        change(state, window, cx);
        state.set_selections(carets, cx);
        let new_line = (moved.line)(top_line);
        let new_row = state.display_map().buffer_line_to_display_row(new_line);
        let moved_down = new_row as f64 - old_row as f64;
        state.set_scroll_y_f64(scrolled - moved_down * row_height, cx);
    });
}
