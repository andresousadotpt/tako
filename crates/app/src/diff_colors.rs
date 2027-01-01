use std::collections::HashMap;

use gpui::{AnyElement, App, ElementId, IntoElement, Pixels, SharedString, Window};
use gpui_component::diff::{
    DiffAnnotation, DiffDecoration, DiffLinePosition, DiffLineRange, DiffSide, DiffSpanHighlight,
};

use crate::marked_lines::MarkedLine;
use crate::parts::marked_row::{code_column, marked_row, more_marked_row};
use crate::story_files::{ChangedRow, TextDiff};
use crate::theme::{TakoTheme, hsla};

#[derive(Default)]
pub struct Marks {
    lines: HashMap<DiffLinePosition, MarkedLine>,
    pub rows: Vec<DiffAnnotation>,
    widest_number: usize,
}

impl Marks {
    pub fn of(shown: &[&TextDiff]) -> Marks {
        let mut marks = Marks::default();
        for text in shown {
            marks.widest_number = marks.widest_number.max(text.widest_number);
            for marked in &text.marked {
                marks.add(marked);
            }
        }
        marks
    }

    fn add(&mut self, marked: &MarkedLine) {
        let line = &marked.line;
        let mut add_row = |row| {
            self.rows
                .push(DiffAnnotation::line(id_at(row, line), line.clone()));
        };
        add_row("marks");
        if marked.more_below > 0 {
            add_row("more");
        }
        self.lines.insert(line.clone(), marked.clone());
    }

    pub fn render_row(
        &self,
        row: &DiffAnnotation,
        line: &DiffLinePosition,
        width: Pixels,
        window: &Window,
        cx: &App,
    ) -> Option<AnyElement> {
        let marked = self.lines.get(line)?;
        let is = |kind: &str| row.id() == &ElementId::from(id_at(kind, line));
        let column = code_column(self.widest_number, window);
        let shown = if is("marks") {
            marked_row(id_at("marks", line), marked, column, width, window, cx)
        } else if is("more") {
            more_marked_row(marked, column, width, window, cx)
        } else {
            return None;
        };
        Some(shown.into_any_element())
    }
}

pub fn id_at(row: &str, line: &DiffLinePosition) -> SharedString {
    let side = match line.side() {
        DiffSide::Original => "old",
        DiffSide::Modified => "new",
    };
    format!("{row}-{side}-{}-{}", line.line(), line.path()).into()
}

pub fn color_of_your_line(line: &DiffLinePosition, cx: &App) -> DiffDecoration {
    let (path, number) = (line.path().clone(), line.line());
    let line = DiffLineRange::new(path, line.side(), number, number);
    DiffDecoration::new(line).with_background(hsla(cx.palette().ice))
}

pub fn line_color(row: &ChangedRow, cx: &App) -> DiffDecoration {
    let palette = cx.palette();
    let color = if row.is_removed() {
        palette.error_box
    } else {
        palette.success_box
    };
    let line = DiffLineRange::new(
        row.line.path().clone(),
        row.line.side(),
        row.line.line(),
        row.line.line(),
    );
    DiffDecoration::new(line).with_background(hsla(color))
}

pub fn word_colors(row: &ChangedRow, cx: &App) -> impl Iterator<Item = DiffSpanHighlight> {
    let palette = cx.palette();
    let color = hsla(if row.is_removed() {
        palette.removed_word
    } else {
        palette.added_word
    });
    row.words.iter().map(move |word| {
        DiffSpanHighlight::new(row.line.clone(), word.clone()).with_background(color)
    })
}
