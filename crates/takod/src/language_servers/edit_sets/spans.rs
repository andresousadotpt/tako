use std::borrow::Cow;

use lsp_types::{Position, TextEdit};
use tako_protocol::language_server::{MAX_TEXT_BYTES, SpanEdit, TextPlace, TextSpan};

use crate::language_servers::documents::{Lines, line_start};

const WINDOWS_LINE_END: &str = "\r\n";
const LINE_END: &str = "\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadSpans {
    Overlap,
    NotInTheText,
    TooBig,
}

pub fn span_edits(edits: Vec<TextEdit>, text: &str) -> Result<Vec<SpanEdit>, BadSpans> {
    let lines = Lines::of(text);
    let has_windows_line_ends = text.contains(WINDOWS_LINE_END);
    let mut spans = Vec::with_capacity(edits.len());
    for edit in edits {
        let span = TextSpan {
            start: place(&lines, edit.range.start)?,
            end: place(&lines, edit.range.end)?,
        };
        if span.start > span.end {
            return Err(BadSpans::NotInTheText);
        }
        spans.push(SpanEdit {
            span,
            text: with_the_files_line_ends(&edit.new_text, has_windows_line_ends).into_owned(),
        });
    }
    spans.sort_by_key(|edit| (edit.span.start, edit.span.end));
    let overlaps = |pair: &[SpanEdit]| pair[1].span.start < pair[0].span.end;
    if spans.windows(2).any(overlaps) {
        return Err(BadSpans::Overlap);
    }
    let added: usize = spans.iter().map(|edit| edit.text.len()).sum();
    if text.len() + added > MAX_TEXT_BYTES && length_after(&spans, text) > MAX_TEXT_BYTES {
        return Err(BadSpans::TooBig);
    }
    Ok(spans)
}

fn place(lines: &Lines<'_>, position: Position) -> Result<TextPlace, BadSpans> {
    let end = lines.end();
    if position.line == end.line + 1 && position.character == 0 {
        return Ok(end);
    }
    lines.place(position).ok_or(BadSpans::NotInTheText)
}

fn with_the_files_line_ends(new: &str, has_windows_line_ends: bool) -> Cow<'_, str> {
    if !has_windows_line_ends && !new.contains(WINDOWS_LINE_END) {
        return Cow::Borrowed(new);
    }
    let plain = new.replace(WINDOWS_LINE_END, LINE_END);
    Cow::Owned(if has_windows_line_ends {
        plain.replace(LINE_END, WINDOWS_LINE_END)
    } else {
        plain
    })
}

fn length_after(edits: &[SpanEdit], text: &str) -> usize {
    let line_starts: Vec<usize> = text
        .split_inclusive('\n')
        .scan(0, |next, line| {
            let start = *next;
            *next += line.len();
            Some(start)
        })
        .collect();
    let offset = |place: TextPlace| {
        let line_start = line_starts.get(place.line as usize).copied();
        line_start.unwrap_or(text.len()) + place.column as usize
    };
    let removed: usize = edits
        .iter()
        .map(|edit| offset(edit.span.end) - offset(edit.span.start))
        .sum();
    let added: usize = edits.iter().map(|edit| edit.text.len()).sum();
    text.len() + added - removed
}

pub fn applied(text: &str, edits: &[SpanEdit]) -> String {
    let offset = |place: TextPlace| line_start(text, place.line) + place.column as usize;
    let mut after = text.to_string();
    for edit in edits.iter().rev() {
        after.replace_range(offset(edit.span.start)..offset(edit.span.end), &edit.text);
    }
    after
}

#[cfg(test)]
mod tests;
