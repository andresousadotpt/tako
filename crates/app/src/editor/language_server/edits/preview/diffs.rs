use std::cell::Cell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Styled, Window, canvas, div,
};
use gpui_component::Rope;
use gpui_component::diff::{Diff, DiffHunkSeparator, DiffSide as ViewSide, DiffState};
use gpui_component::input::RopeExt;
use tako_protocol::diff::{ChangedWords, FileDiff};
use tako_protocol::task::DiffSide;

use crate::diff_colors::{Marks, line_color, word_colors};
use crate::editor::disk_edits::DiskEdits;
use crate::editor::edit_sets::changes::FileChange;
use crate::editor::folders::{RealFolders, SessionFolders};
use crate::editor::open_files::shown_path;
use crate::parts::edit_header::{EditHeader, edit_header};
use crate::parts::pinned::pinned_to_the_left;
use crate::parts::row_under::LaterRows;
use crate::story_files::{ChangedRows, FileContent, TextDiff, without_lines};
use crate::story_list::LineCounts;
use crate::theme::{TakoTheme, hsla};

const LINES_AROUND_A_CHANGE: usize = 1;
const LINES_A_CLICK_SHOWS: usize = 5;
const FEWEST_HIDDEN_LINES: usize = 2;
const UNDER_THE_LAST_FILE: SharedString = SharedString::new_static("under the last file");

#[derive(Clone)]
pub struct ShownFile {
    key: SharedString,
    path: PathBuf,
    header: EditHeader,
    text: Option<Arc<TextDiff>>,
}

pub struct SetDiffs {
    files: Vec<ShownFile>,
    rows: ChangedRows,
    marks: Marks,
    diff: Entity<DiffState>,
    width: Cell<Pixels>,
}

pub fn shown_files(files: &[FileChange], folders: &SessionFolders) -> Vec<ShownFile> {
    let folders = folders.real();
    let shown = files.iter().map(|file| ShownFile::of(file, &folders));
    shown.collect()
}

impl ShownFile {
    fn of(change: &FileChange, folders: &RealFolders) -> ShownFile {
        let path = change.some_path();
        let key = SharedString::from(path.display().to_string());
        let text: Option<Arc<TextDiff>> = match FileContent::of(&key, &diff_of(change)) {
            FileContent::Text(text) if !text.hunks.is_empty() => Some(Arc::from(text)),
            FileContent::Text(_) | FileContent::NoText(_) | FileContent::Failed(_) => None,
        };
        let place = folders.place_of(path);
        let shown = |path: &Path| shown_path(folders.place_of(path).as_ref(), path);
        let old_path = change.old_path.as_deref().filter(|old| *old != path);
        let counts = text.as_ref().filter(|text| !text.rows.is_empty());
        let header = EditHeader {
            badge: place.map(|place| place.folder.badge).unwrap_or_default(),
            old_path: old_path.map(shown),
            path: shown(path),
            is_new: change.old_path.is_none(),
            stays_unsaved: change.stays_unsaved,
            counts: counts.map(|text| LineCounts {
                added: text.file.additions() as u32,
                removed: text.file.deletions() as u32,
            }),
        };
        ShownFile {
            key,
            path: path.to_path_buf(),
            header,
            text,
        }
    }
}

fn diff_of(change: &FileChange) -> FileDiff {
    let (before, after) = (change.before.to_string(), change.after.to_string());
    let patch = if before == after {
        unchanged_after_the_first_line(&before)
    } else {
        up_to_the_last_change(&before, &after)
    };
    FileDiff {
        patch,
        words: changed_words(change),
        no_text: None,
        no_lines: None,
        revision: 0,
    }
}

fn up_to_the_last_change(before: &str, after: &str) -> String {
    let edits = DiskEdits::between(before, after);
    let old = lines_to_show(before, edits.old_lines().last());
    let new = lines_to_show(after, edits.new_lines().last());
    let every_line = old.lines().count();
    edits.hunks(old, new, every_line)
}

fn lines_to_show(text: &str, last_change: Option<Range<usize>>) -> &str {
    let change_ends = last_change.map_or(0, |lines| lines.end);
    let shown = change_ends + LINES_AROUND_A_CHANGE;
    let hidden = text.split_inclusive('\n').skip(shown);
    let hidden: Vec<usize> = hidden.map(str::len).collect();
    if hidden.len() < FEWEST_HIDDEN_LINES {
        return text;
    }
    &text[..text.len() - hidden.iter().sum::<usize>()]
}

fn unchanged_after_the_first_line(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let hunk = |first: usize, lines: &[&str]| {
        let count = lines.len();
        let shown = lines.iter().map(|line| format!(" {line}\n"));
        format!("@@ -{first},{count} +{first},{count} @@\n") + &shown.collect::<String>()
    };
    match lines.split_at_checked(1) {
        Some((first, [])) => hunk(1, first),
        Some((first, rest)) => hunk(1, first) + &hunk(2, rest),
        None => String::new(),
    }
}

fn changed_words(change: &FileChange) -> Vec<ChangedWords> {
    let mut words = Vec::new();
    for (old, new) in change.edit.iter().flat_map(|edit| edit.moves()) {
        let old = in_one_line(DiffSide::Old, old.start, old.end, &change.before);
        let new = in_one_line(DiffSide::New, new.start, new.end, &change.after);
        if let (Some(old), Some(new)) = (old, new) {
            words.extend([old, new].into_iter().filter(|word| word.start < word.end));
        }
    }
    words
}

fn in_one_line(side: DiffSide, start: usize, end: usize, text: &Rope) -> Option<ChangedWords> {
    let (first, last) = (text.offset_to_point(start), text.offset_to_point(end));
    (first.row == last.row).then_some(ChangedWords {
        side,
        line: first.row as u32 + 1,
        start: first.column as u32,
        end: last.column as u32,
    })
}

impl SetDiffs {
    pub fn new(files: Vec<ShownFile>, cx: &mut App) -> SetDiffs {
        let diff = cx.new(|cx| {
            DiffState::new([], cx)
                .with_inline_unit(None)
                .with_context_lines(Some(LINES_AROUND_A_CHANGE))
                .with_expansion_lines(LINES_A_CLICK_SHOWS)
                .with_min_collapsed_lines(FEWEST_HIDDEN_LINES)
        });
        let texts: Vec<&TextDiff> = files.iter().filter_map(ShownFile::diff).collect();
        let (rows, marks) = (ChangedRows::of(texts.iter().copied()), Marks::of(&texts));
        let shown = files.iter().flat_map(|file| {
            let lines = file.text.as_ref().map(|text| text.file.clone());
            without_lines(&file.key).into_iter().chain(lines)
        });
        let shown = shown.chain(without_lines(&UNDER_THE_LAST_FILE));
        let shown: Vec<_> = shown.collect();
        diff.update(cx, |diff, cx| diff.set_files(shown, cx));
        SetDiffs {
            files,
            rows,
            marks,
            diff,
            width: Cell::default(),
        }
    }

    pub fn starting_with(&self, path: &Path, cx: &mut App) -> SetDiffs {
        let mut files = self.files.clone();
        files.sort_by_key(|file| file.path != path);
        SetDiffs::new(files, cx)
    }

    pub fn render(self: &Rc<SetDiffs>, cx: &App) -> impl IntoElement + use<> {
        let tops = [ViewSide::Original, ViewSide::Modified]
            .map(|side| self.diff.read(cx).top_visible_line(side));
        let near = self.rows.near(tops.iter().flatten());
        let (with_rows, with_headers, measured) = (self.clone(), self.clone(), self.clone());
        let later_rows = LaterRows::of(&self.marks.rows);
        let diff = Diff::new(&self.diff)
            .border_0()
            .header_visible(false)
            .hunk_separator(DiffHunkSeparator::LineInfo)
            .change_background(false)
            .decorations(near.iter().map(|row| line_color(row, cx)))
            .span_highlights(near.iter().flat_map(|row| word_colors(row, cx)))
            .annotations(self.marks.rows.clone())
            .render_annotation(move |row, window, cx| {
                let shown = row.position().and_then(|line| {
                    let width = with_rows.width.get();
                    with_rows.marks.render_row(row, line, width, window, cx)
                });
                let drawn = shown.unwrap_or_else(|| div().into_any_element());
                later_rows.add_the_missing_border(row, drawn)
            })
            .notice(move |file, _: &mut Window, cx| {
                Some(pinned_to_the_left(with_headers.header(file.path(), cx)))
            });
        let measure = canvas(
            move |bounds, _, _| measured.width.set(bounds.size.width),
            |_, _, _, _| {},
        );
        div()
            .size_full()
            .child(measure.absolute().size_full())
            .child(diff)
    }

    fn header(&self, key: &SharedString, cx: &App) -> AnyElement {
        let line = || div().h_px().w_full().bg(hsla(cx.palette().border));
        let Some(number) = self.files.iter().position(|file| file.key == *key) else {
            return div().w(self.width.get()).child(line()).into_any_element();
        };
        let file = &self.files[number];
        let selector = format!("edited-{}", file.header.path);
        div()
            .w(self.width.get())
            .block_mouse_except_scroll()
            .debug_selector(move || selector)
            .children((number > 0).then(line))
            .child(edit_header(&file.header, cx))
            .into_any_element()
    }

    #[cfg(test)]
    pub fn text(&self) -> Vec<String> {
        let files = self.files.iter().map(|file| {
            let changed = file.text.iter().flat_map(|text| text.hunks.lines());
            let changed = changed.filter(|line| line.starts_with(['+', '-']));
            let changed: Vec<&str> = changed.collect();
            format!("{}\n{}", file.header.text(), changed.join("\n"))
        });
        files.collect()
    }
}

impl ShownFile {
    fn diff(&self) -> Option<&TextDiff> {
        self.text.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_after_the_last_change_dont_show() {
        let hunk = up_to_the_last_change("a\nb\nc\nd\ne\n", "a\nB\nc\nd\ne\n");
        assert_eq!(hunk, "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n");
        assert_eq!(up_to_the_last_change("", "a\n"), "@@ -0,0 +1,1 @@\n+a\n");
    }

    #[test]
    fn one_last_line_shows_because_a_fold_would_be_as_tall() {
        let hunk = up_to_the_last_change("a\nb\nc\nd\n", "a\nB\nc\nd\n");
        assert_eq!(hunk, "@@ -1,4 +1,4 @@\n a\n-b\n+B\n c\n d\n");
    }

    #[test]
    fn a_file_that_only_moves_shows_its_first_line_and_folds_the_rest() {
        assert_eq!(unchanged_after_the_first_line(""), "");
        assert_eq!(
            unchanged_after_the_first_line("a\n"),
            "@@ -1,1 +1,1 @@\n a\n"
        );
        assert_eq!(
            unchanged_after_the_first_line("a\nb\nc"),
            "@@ -1,1 +1,1 @@\n a\n@@ -2,2 +2,2 @@\n b\n c\n"
        );
    }
}
