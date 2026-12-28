use std::collections::HashMap;
use std::ops::Range;

use gpui::SharedString;
use gpui_component::diff::{DiffFile, DiffLinePosition, DiffSide as ViewSide};
use jiff::Timestamp;
use tako_protocol::diff::{ChangedWords, FileDiff, NoLines, NoText, quoted_name};
use tako_protocol::task::DiffSide;

use crate::marked_lines::{MarkedLine, marked_lines};

const HUNK: &str = "@@ ";
const OLD_MODE: &str = "old mode ";
const NEW_MODE: &str = "new mode ";
const REGULAR_FILE: &str = "100";
const ROWS_AROUND_THE_TOP: usize = 120;

pub enum FileContent {
    Text(Box<TextDiff>),
    NoText(NoText),
    Failed(DiffFailure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffFailure {
    pub message: String,
    pub at: Timestamp,
}

pub struct TextDiff {
    pub file: DiffFile,
    pub hunks: String,
    pub rows: Vec<ChangedRow>,
    pub marked: Vec<MarkedLine>,
    pub widest_number: usize,
    pub modes: Option<Modes>,
    pub no_lines: Option<NoLines>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Modes {
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedRow {
    pub line: DiffLinePosition,
    pub words: Vec<Range<usize>>,
    next_old_line: usize,
    next_new_line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Removed,
    Added,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatchLine<'a> {
    pub kind: LineKind,
    pub text: &'a str,
    next_old_line: usize,
    next_new_line: usize,
}

#[derive(Debug, Default)]
pub struct ChangedRows {
    rows: Vec<ChangedRow>,
    files: HashMap<SharedString, Range<usize>>,
}

impl FileContent {
    pub fn failed(message: String) -> FileContent {
        FileContent::Failed(DiffFailure {
            message,
            at: Timestamp::now(),
        })
    }

    pub fn of(key: &SharedString, diff: &FileDiff) -> FileContent {
        if let Some(no_text) = diff.no_text {
            return FileContent::NoText(no_text);
        }
        let hunks = hunks_of(&diff.patch);
        match parse(key, hunks) {
            Ok(file) => FileContent::Text(Box::new(TextDiff {
                file,
                hunks: hunks.to_string(),
                rows: changed_rows(key, hunks, &diff.words),
                marked: marked_lines(changed_lines(key, hunks)),
                widest_number: widest_number(hunks),
                modes: modes_of(&diff.patch),
                no_lines: diff.no_lines,
            })),
            Err(error) => FileContent::failed(error),
        }
    }
}

pub fn without_lines(key: &SharedString) -> Option<DiffFile> {
    parse(key, "").ok()
}

fn hunks_of(patch: &str) -> &str {
    if patch.starts_with(HUNK) {
        return patch;
    }
    patch
        .find(&format!("\n{HUNK}"))
        .map_or("", |before| &patch[before + 1..])
}

fn modes_of(patch: &str) -> Option<Modes> {
    let mode = |name: &str| {
        let line = patch
            .lines()
            .take_while(|line| !line.starts_with(HUNK))
            .find_map(|line| line.strip_prefix(name))?;
        Some(line.strip_prefix(REGULAR_FILE).unwrap_or(line).to_string())
    };
    Some(Modes {
        old: mode(OLD_MODE)?,
        new: mode(NEW_MODE)?,
    })
}

fn parse(key: &str, hunks: &str) -> Result<DiffFile, String> {
    let old = quoted_name("a/", key);
    let new = quoted_name("b/", key);
    let mut patch = format!("diff --git {old} {new}\n");
    if !hunks.is_empty() {
        patch.push_str(&format!("--- {old}\n+++ {new}\n{hunks}"));
    }
    DiffFile::parse(&patch)
        .map_err(|error| error.to_string())?
        .pop()
        .ok_or_else(|| "The patch has no file.".to_string())
}

fn changed_rows(key: &SharedString, hunks: &str, words: &[ChangedWords]) -> Vec<ChangedRow> {
    let mut words_of: HashMap<(ViewSide, usize), Vec<Range<usize>>> = HashMap::new();
    for word in words {
        words_of
            .entry((view_side(word.side), word.line as usize))
            .or_default()
            .push(word.start as usize..word.end as usize);
    }
    patch_lines(hunks)
        .filter_map(|line| {
            let position = line.changed_at(key)?;
            let place = (position.side(), position.line());
            Some(ChangedRow {
                line: position,
                words: words_of.remove(&place).unwrap_or_default(),
                next_old_line: line.next_old_line,
                next_new_line: line.next_new_line,
            })
        })
        .collect()
}

fn changed_lines<'a>(
    key: &SharedString,
    hunks: &'a str,
) -> impl Iterator<Item = (DiffLinePosition, LineKind, &'a str)> {
    patch_lines(hunks).filter_map(move |line| Some((line.changed_at(key)?, line.kind, line.text)))
}

fn widest_number(hunks: &str) -> usize {
    patch_lines(hunks)
        .map(|line| line.next_old_line.max(line.next_new_line).saturating_sub(1))
        .max()
        .unwrap_or_default()
}

pub fn patch_lines(hunks: &str) -> impl Iterator<Item = PatchLine<'_>> + Clone {
    let (mut old, mut new) = (0, 0);
    hunks.lines().filter_map(move |line| {
        let kind = match line.as_bytes().first() {
            Some(b'@') => {
                (old, new) = first_lines(line).unwrap_or((old, new));
                return None;
            }
            Some(b'\\') => return None,
            Some(b'-') => LineKind::Removed,
            Some(b'+') => LineKind::Added,
            _ => LineKind::Unchanged,
        };
        old += usize::from(kind != LineKind::Added);
        new += usize::from(kind != LineKind::Removed);
        Some(PatchLine {
            kind,
            text: line.get(1..).unwrap_or_default(),
            next_old_line: old,
            next_new_line: new,
        })
    })
}

impl PatchLine<'_> {
    fn changed_at(&self, key: &SharedString) -> Option<DiffLinePosition> {
        let side = match self.kind {
            LineKind::Removed => DiffSide::Old,
            LineKind::Added => DiffSide::New,
            LineKind::Unchanged => return None,
        };
        let number = self.number_on(side)?;
        Some(DiffLinePosition::new(key.clone(), view_side(side), number))
    }

    pub fn number_on(&self, side: DiffSide) -> Option<usize> {
        match (side, self.kind) {
            (DiffSide::Old, LineKind::Added) | (DiffSide::New, LineKind::Removed) => None,
            (DiffSide::Old, _) => Some(self.next_old_line - 1),
            (DiffSide::New, _) => Some(self.next_new_line - 1),
        }
    }
}

fn first_lines(header: &str) -> Option<(usize, usize)> {
    let mut ranges = header.split(' ').skip(1);
    let mut first = |sign: char| {
        let range = ranges.next()?.strip_prefix(sign)?;
        range.split(',').next()?.parse().ok()
    };
    Some((first('-')?, first('+')?))
}

pub fn view_side(side: DiffSide) -> ViewSide {
    match side {
        DiffSide::Old => ViewSide::Original,
        DiffSide::New => ViewSide::Modified,
    }
}

impl ChangedRow {
    pub fn is_removed(&self) -> bool {
        self.line.side() == ViewSide::Original
    }
}

impl ChangedRows {
    pub fn of<'a>(files: impl Iterator<Item = &'a TextDiff>) -> ChangedRows {
        let mut all = ChangedRows::default();
        for text in files {
            let start = all.rows.len();
            all.rows.extend(text.rows.iter().cloned());
            all.files
                .insert(text.file.path().clone(), start..all.rows.len());
        }
        all
    }

    pub fn near<'a>(&self, tops: impl IntoIterator<Item = &'a DiffLinePosition>) -> &[ChangedRow] {
        let first = tops
            .into_iter()
            .map(|top| self.first_after(top))
            .max()
            .unwrap_or_default();
        let start = first.saturating_sub(ROWS_AROUND_THE_TOP);
        let end = (first + ROWS_AROUND_THE_TOP).min(self.rows.len());
        &self.rows[start..end]
    }

    fn first_after(&self, top: &DiffLinePosition) -> usize {
        let Some(file) = self.files.get(top.path()) else {
            return 0;
        };
        let next_line = |row: &ChangedRow| match top.side() {
            ViewSide::Original => row.next_old_line,
            ViewSide::Modified => row.next_new_line,
        };
        file.start + self.rows[file.clone()].partition_point(|row| next_line(row) < top.line())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: &str = "/w/sync-service/writer/src/client.ts";

    fn diff(patch: &str, words: Vec<ChangedWords>) -> FileDiff {
        FileDiff {
            patch: patch.to_string(),
            words,
            no_text: None,
            no_lines: None,
            revision: 1,
        }
    }

    fn text(key: &str, diff: &FileDiff) -> TextDiff {
        match FileContent::of(&key.to_string().into(), diff) {
            FileContent::Text(text) => *text,
            _ => panic!("{key} has no text"),
        }
    }

    fn rows(rows: &[ChangedRow]) -> Vec<(char, usize)> {
        rows.iter()
            .map(|row| (if row.is_removed() { '-' } else { '+' }, row.line.line()))
            .collect()
    }

    #[test]
    fn the_key_takes_the_place_of_every_name_in_the_patch() {
        let patches = [
            "diff --git a/client.ts b/client.ts\n--- a/client.ts\n+++ b/client.ts\n@@ -1 +1 @@\n-a\n+b\n",
            "diff --git a/client.ts b/client.ts\nnew file mode 100644\n--- /dev/null\n+++ b/client.ts\n@@ -0,0 +1 @@\n+b\n",
            "diff --git a/client.ts b/client.ts\ndeleted file mode 100644\n--- a/client.ts\n+++ /dev/null\n@@ -1 +0,0 @@\n-a\n",
            "diff --git a/old.ts b/client.ts\nrename from old.ts\nrename to client.ts\n--- a/old.ts\n+++ b/client.ts\n@@ -1 +1 @@\n-a\n+b\n",
        ];
        for patch in patches {
            let text = text(CLIENT, &diff(patch, Vec::new()));
            assert_eq!(text.file.path(), CLIENT, "{patch}");
            assert_eq!(
                text.file.additions() + text.file.deletions(),
                text.rows.len()
            );
        }
    }

    #[test]
    fn an_odd_name_still_parses() {
        for name in ["a b.ts", "a\tb.ts", "a\"b\\.ts", "é ü.ts", "a\nb.ts"] {
            let key = format!("/w/my work/{name}");
            let text = text(&key, &diff("@@ -1 +1 @@\n-a\n+b\n", Vec::new()));
            assert_eq!(text.file.path(), key.as_str());
            assert_eq!(
                without_lines(&key.clone().into()).unwrap().path(),
                key.as_str()
            );
        }
    }

    #[test]
    fn a_change_with_no_hunk_has_no_lines() {
        let moved = "diff --git a/a.ts b/b.ts\nrename from a.ts\nrename to b.ts\n";
        let text = text(CLIENT, &diff(moved, Vec::new()));
        assert!(text.rows.is_empty());
        assert_eq!(text.file.additions(), 0);
    }

    #[test]
    fn a_mode_change_has_both_modes() {
        let modes = |patch| text(CLIENT, &diff(patch, Vec::new())).modes;
        let to_run = "diff --git a/seed.sh b/seed.sh\nold mode 100644\nnew mode 100755\n";
        let expected = Modes {
            old: "644".to_string(),
            new: "755".to_string(),
        };
        assert_eq!(modes(to_run), Some(expected));
        assert_eq!(modes("@@ -1 +1 @@\n-old mode 1\n+new mode 2\n"), None);
        assert_eq!(modes("@@ -1,2 +1,2 @@\n old mode 1\n-a\n+b\n"), None);
    }

    #[test]
    fn a_changed_row_has_its_line_and_its_words() {
        let patch = "@@ -40,3 +40,4 @@ class Sync {\n sync() {\n-  push(a)\n+  retry(a)\n+  done()\n }\n@@ -90 +91 @@\n-x\n\\ No newline at end of file\n+y\n";
        let words = vec![ChangedWords {
            side: DiffSide::New,
            line: 41,
            start: 2,
            end: 7,
        }];
        let text = text(CLIENT, &diff(patch, words));
        assert_eq!(
            rows(&text.rows),
            [('-', 41), ('+', 41), ('+', 42), ('-', 90), ('+', 91)]
        );
        assert_eq!(text.rows[1].words.first(), Some(&(2..7)));
        assert!(text.rows[2].words.is_empty());
        for row in &text.rows {
            assert!(
                text.file.source_lines().any(|(line, _)| line == row.line),
                "{row:?}"
            );
        }
    }

    #[test]
    fn a_file_with_no_text_says_why() {
        let binary = FileDiff {
            no_text: Some(NoText::Binary),
            ..FileDiff::default()
        };
        assert!(matches!(
            FileContent::of(&CLIENT.into(), &binary),
            FileContent::NoText(NoText::Binary)
        ));
    }

    #[test]
    fn a_patch_that_doesnt_parse_fails_with_a_reason() {
        let broken = diff("@@ -1,9 +1,9 @@\n-a\n", Vec::new());
        assert!(matches!(
            FileContent::of(&CLIENT.into(), &broken),
            FileContent::Failed(_)
        ));
    }

    #[test]
    fn only_rows_near_the_top_line_are_marked() {
        let lines: String = (0..1000).map(|_| " same\n-old\n+new\n").collect();
        let patch = format!("@@ -1,2000 +1,2000 @@\n{lines}");
        let text = text(CLIENT, &diff(&patch, Vec::new()));
        let all = ChangedRows::of([&text].into_iter());
        let top = DiffLinePosition::new(CLIENT, ViewSide::Modified, 1000);
        let near = all.near([&top]);
        assert_eq!(near.len(), 2 * ROWS_AROUND_THE_TOP);
        assert!(near.iter().any(|row| row.line == top));
        assert_eq!(all.near([]).len(), ROWS_AROUND_THE_TOP);
    }

    #[test]
    fn a_long_removed_block_is_marked_where_you_read() {
        let lines: String = (0..1000).map(|_| "-old\n").collect();
        let patch = format!("@@ -1,1000 +0,0 @@\n{lines}");
        let text = text(CLIENT, &diff(&patch, Vec::new()));
        let all = ChangedRows::of([&text].into_iter());
        let top = DiffLinePosition::new(CLIENT, ViewSide::Original, 700);
        assert!(all.near([&top]).iter().any(|row| row.line == top));
    }
}
