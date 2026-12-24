pub mod changes;
pub mod disk_steps;

use std::ops::Range;
use std::path::Path;

use gpui_component::Rope;
use gpui_component::input::RopeExt;
use tako_protocol::language_server::{EditBase, EditSet, SpanEdit, TextPlace};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OneEdit {
    pub replaced: Range<usize>,
    pub text: String,
    moves: Vec<Move>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    old: Range<usize>,
    new: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoesntFit;

pub fn edits_of_one_file(
    set: EditSet,
    path: &Path,
    version: i32,
) -> Result<Vec<SpanEdit>, DoesntFit> {
    let mut files = set.files.into_iter();
    match (files.next(), files.next()) {
        (None, _) => Ok(Vec::new()),
        (Some(file), None) if file.path == path && file.base == EditBase::Version(version) => {
            Ok(file.edits)
        }
        _ => Err(DoesntFit),
    }
}

impl OneEdit {
    pub fn of(edits: &[SpanEdit], text: &Rope) -> Result<Option<OneEdit>, DoesntFit> {
        let mut spans = Vec::with_capacity(edits.len());
        for edit in edits {
            let old = offset(text, edit.span.start)?..offset(text, edit.span.end)?;
            spans.push((old, edit.text.as_str()));
        }
        spans.sort_by_key(|(old, _)| (old.start, old.end));
        let overlaps = |pair: &[(Range<usize>, &str)]| pair[1].0.start < pair[0].0.end;
        let is_backwards = |(old, _): &(Range<usize>, &str)| old.start > old.end;
        if spans.iter().any(is_backwards) || spans.windows(2).any(overlaps) {
            return Err(DoesntFit);
        }
        let (Some(first), Some(last)) = (spans.first(), spans.last()) else {
            return Ok(None);
        };
        let replaced = first.0.start..last.0.end;
        let (mut new, mut at, mut moves) = (String::new(), replaced.start, Vec::new());
        for (old, inserted) in spans {
            new.extend(text.slice(at..old.start).chunks());
            let start = replaced.start + new.len();
            new.push_str(inserted);
            at = old.end;
            let end = replaced.start + new.len();
            moves.push(Move {
                old,
                new: start..end,
            });
        }
        if text.slice(replaced.clone()) == new.as_str() {
            return Ok(None);
        }
        let edit = OneEdit {
            replaced,
            text: new,
            moves,
        };
        Ok(Some(edit.that_never_looks_typed(text)))
    }

    fn that_never_looks_typed(mut self, text: &Rope) -> OneEdit {
        let looks_typed = self.replaced.is_empty() && !self.text.contains('\n');
        if !looks_typed {
            return self;
        }
        let at = self.replaced.start;
        if let Some(before) = text.chars_at(at).reversed().next() {
            self.replaced.start -= before.len_utf8();
            self.text.insert(0, before);
        } else if let Some(after) = text.chars_at(at).next() {
            self.replaced.end += after.len_utf8();
            self.text.push(after);
        }
        self
    }

    pub fn moved_offset(&self, offset: usize) -> usize {
        let before = self
            .moves
            .iter()
            .take_while(|edit| edit.old.start <= offset);
        match before.last() {
            None => offset,
            Some(edit) if offset >= edit.old.end => edit.new.end + (offset - edit.old.end),
            Some(edit) => self.inside(edit, offset - edit.old.start),
        }
    }

    fn inside(&self, edit: &Move, column: usize) -> usize {
        let first = edit.new.start - self.replaced.start;
        let text = &self.text[first..first + edit.new.len()];
        edit.new.start + text.floor_char_boundary(column)
    }

    pub fn moved_line(&self, line: usize, old: &Rope, new: &Rope) -> usize {
        let start = self.moved_offset(old.line_start_offset(line));
        new.offset_to_point(start).row
    }

    pub fn back(self, before: &Rope, after: &Rope) -> OneEdit {
        let end = self.replaced.start + self.text.len();
        let turned = self.moves.into_iter().map(|edit| Move {
            old: edit.new,
            new: edit.old,
        });
        let back = OneEdit {
            replaced: self.replaced.start..end,
            text: before.slice(self.replaced).to_string(),
            moves: turned.collect(),
        };
        back.that_never_looks_typed(after)
    }

    pub fn moves(&self) -> impl Iterator<Item = (&Range<usize>, &Range<usize>)> {
        self.moves.iter().map(|edit| (&edit.old, &edit.new))
    }

    pub fn apply(&self, text: &Rope) -> Rope {
        let mut after = text.clone();
        after.replace(self.replaced.clone(), &self.text);
        after
    }
}

fn offset(text: &Rope, place: TextPlace) -> Result<usize, DoesntFit> {
    let (row, column) = (place.line as usize, place.column as usize);
    if row >= text.lines_len() || column > text.line_len(row) {
        return Err(DoesntFit);
    }
    let offset = text.line_start_offset(row) + column;
    text.is_char_boundary(offset)
        .then_some(offset)
        .ok_or(DoesntFit)
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::{FileEdits, TextSpan};

    use super::*;

    const CODE: &str = "let é = \"🐙\"; b\n  call(a,b)\n";

    fn place(offset: usize, text: &str) -> TextPlace {
        let before = &text[..offset];
        let line_start = before.rfind('\n').map_or(0, |end| end + 1);
        TextPlace {
            line: before.matches('\n').count() as u32,
            column: (offset - line_start) as u32,
        }
    }

    fn edit(old: Range<usize>, new: &str, text: &str) -> SpanEdit {
        SpanEdit {
            span: TextSpan {
                start: place(old.start, text),
                end: place(old.end, text),
            },
            text: new.to_string(),
        }
    }

    fn one_edit(edits: &[SpanEdit], text: &str) -> OneEdit {
        OneEdit::of(edits, &Rope::from(text)).unwrap().unwrap()
    }

    fn after(edits: &[SpanEdit], text: &str) -> String {
        let one = one_edit(edits, text);
        one.apply(&Rope::from(text)).to_string()
    }

    struct Dice(u64);

    impl Dice {
        fn below(&mut self, most: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as usize % most
        }
    }

    #[test]
    fn random_edits_give_the_same_text_as_one_by_one() {
        let mut dice = Dice(8);
        let ends = CODE.char_indices().map(|(start, _)| start);
        let ends: Vec<usize> = ends.chain([CODE.len()]).collect();
        for round in 0..1_000 {
            let (mut edits, mut expected) = (Vec::new(), CODE.to_string());
            let mut last = ends.len() - 1;
            while last > 4 {
                let first = last - dice.below(4);
                let new = ["", "x", "🐙", "a\nb"][dice.below(4)];
                let old = ends[first]..ends[last];
                expected.replace_range(old.clone(), new);
                edits.insert(dice.below(edits.len() + 1), edit(old, new, CODE));
                last = first.saturating_sub(1 + dice.below(4));
            }
            let text = Rope::from(CODE);
            let changed = OneEdit::of(&edits, &text).unwrap();
            let changed = changed.map_or(text.clone(), |one| one.apply(&text));
            assert_eq!(changed.to_string(), expected, "{round}: {edits:?}");
            if let Some(one) = OneEdit::of(&edits, &text).unwrap() {
                let back = one.back(&text, &changed);
                assert_eq!(back.apply(&changed), text, "{round}: {edits:?}");
            }
        }
    }

    #[test]
    fn your_caret_stays_on_its_word() {
        let call = CODE.find("call").unwrap();
        let comma = CODE.find(",b").unwrap() + 1;
        let edits = [
            edit(0..0, "use a;\n", CODE),
            edit(call - 2..call, "    ", CODE),
            edit(comma..comma, " ", CODE),
        ];
        let one = one_edit(&edits, CODE);
        let new = after(&edits, CODE);
        assert_eq!(one.moved_offset(call), new.find("call").unwrap());
        assert_eq!(one.moved_offset(call + 3), new.find("ll(").unwrap() + 1);
        assert_eq!(one.moved_offset(comma), new.find("b)").unwrap());
        assert_eq!(one.moved_offset(0), new.find("let").unwrap());
        assert_eq!(one.moved_offset(CODE.len()), new.len());
    }

    #[test]
    fn a_caret_in_a_replaced_word_stays_in_it() {
        let call = CODE.find("call").unwrap();
        let one = one_edit(&[edit(call..call + 4, "é🐙", CODE)], CODE);
        assert_eq!(one.moved_offset(call), call);
        assert_eq!(one.moved_offset(call + 3), call + 2);
        assert_eq!(one.moved_offset(call + 4), call + 6);
    }

    #[test]
    fn only_new_letters_replace_the_letter_next_to_them() {
        let call = CODE.find("call").unwrap();
        let one = one_edit(&[edit(call..call, "await ", CODE)], CODE);
        assert_eq!(one.replaced, call - 1..call);
        assert_eq!(one.text, " await ");
        assert_eq!(one.moved_offset(call), call + "await ".len());
        let one = one_edit(&[edit(0..0, "x", "🐙")], "🐙");
        assert_eq!((one.replaced, &*one.text), (0..4, "x🐙"));
        let one = one_edit(&[edit(0..0, "x", "")], "");
        assert_eq!((one.replaced, &*one.text), (0..0, "x"));
    }

    #[test]
    fn edits_that_change_nothing_are_no_edit() {
        let text = Rope::from(CODE);
        assert_eq!(OneEdit::of(&[], &text), Ok(None));
        let same = edit(0..3, "let", CODE);
        assert_eq!(OneEdit::of(&[same], &text), Ok(None));
    }

    #[test]
    fn edits_that_dont_fit_are_refused() {
        let text = Rope::from(CODE);
        let overlap = [edit(0..4, "a", CODE), edit(2..6, "b", CODE)];
        assert_eq!(OneEdit::of(&overlap, &text), Err(DoesntFit));
        let at = |line, column| {
            let place = TextPlace { line, column };
            let span = TextSpan {
                start: place,
                end: place,
            };
            let text = "a".to_string();
            SpanEdit { span, text }
        };
        for wrong in [at(9, 0), at(0, 99), at(0, 5)] {
            assert_eq!(OneEdit::of(&[wrong], &text), Err(DoesntFit));
        }
    }

    #[test]
    fn a_set_must_be_for_the_file_and_the_text_you_see() {
        let path = Path::new("/code/api/retry.rs");
        let edits = vec![edit(0..3, "a", CODE)];
        let file = |path: &Path, version| FileEdits {
            path: path.to_path_buf(),
            base: EditBase::Version(version),
            rename_from: None,
            edits: edits.clone(),
        };
        let check = |files| {
            let set = EditSet {
                files,
                new_name: None,
            };
            edits_of_one_file(set, path, 4)
        };
        assert_eq!(check(vec![file(path, 4)]), Ok(edits.clone()));
        assert_eq!(check(Vec::new()), Ok(Vec::new()));
        let other = Path::new("/code/api/jobs.rs");
        for wrong in [
            vec![file(path, 3)],
            vec![file(other, 4)],
            vec![file(path, 4), file(other, 4)],
        ] {
            assert_eq!(check(wrong), Err(DoesntFit));
        }
    }
}
