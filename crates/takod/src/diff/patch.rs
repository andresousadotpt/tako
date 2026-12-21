use std::fmt::Write;
use std::ops::Range;

use super::Version;

const NO_FILE: &str = "/dev/null";
const NO_NEWLINE: &str = "\n\\ No newline at end of file\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

pub fn headers(old: Option<Version>, new: Option<Version>, has_hunks: bool) -> String {
    let (Some(old_path), Some(new_path)) = (
        old.or(new).map(|version| version.path),
        new.or(old).map(|version| version.path),
    ) else {
        return String::new();
    };
    let old_name = quoted("a/", old_path);
    let new_name = quoted("b/", new_path);
    let mut headers = format!("diff --git {old_name} {new_name}\n");
    headers.push_str(&change_lines(old, new));
    if has_hunks {
        let old_name = old.map_or(NO_FILE.to_string(), |_| ended(old_name));
        let new_name = new.map_or(NO_FILE.to_string(), |_| ended(new_name));
        headers.push_str(&format!("--- {old_name}\n+++ {new_name}\n"));
    }
    headers
}

fn change_lines(old: Option<Version>, new: Option<Version>) -> String {
    match (old, new) {
        (None, Some(new)) => format!("new file mode {}\n", new.mode),
        (Some(old), None) => format!("deleted file mode {}\n", old.mode),
        (Some(old), Some(new)) => {
            let mut lines = String::new();
            if old.mode != new.mode {
                lines.push_str(&format!("old mode {}\nnew mode {}\n", old.mode, new.mode));
            }
            if old.path != new.path {
                let (from, to) = (quoted("", old.path), quoted("", new.path));
                lines.push_str(&format!("rename from {from}\nrename to {to}\n"));
            }
            lines
        }
        (None, None) => String::new(),
    }
}

fn ended(name: String) -> String {
    if name.contains(' ') {
        name + "\t"
    } else {
        name
    }
}

fn quoted(prefix: &str, path: &str) -> String {
    let needs_quotes = |c: char| c.is_ascii_control() || c == '"' || c == '\\';
    if !path.contains(needs_quotes) {
        return format!("{prefix}{path}");
    }
    let mut quoted = format!("\"{prefix}");
    for c in path.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            c if c.is_ascii_control() => quoted.push_str(&format!("\\{:03o}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

pub fn push_hunks(
    patch: &mut String,
    old_lines: &[&str],
    new_lines: &[&str],
    blocks: &[Block],
    context: usize,
) {
    let mut left = blocks;
    while let Some(first) = left.first() {
        let count = blocks_in_one_hunk(left, context);
        let (hunk, rest) = left.split_at(count);
        left = rest;
        let last = &hunk[count - 1];
        let before = first.old.start.min(context);
        let after = (old_lines.len() - last.old.end).min(context);
        let old = first.old.start - before..last.old.end + after;
        let new = first.new.start - before..last.new.end + after;
        let _ = writeln!(patch, "@@ -{} +{} @@", range(&old), range(&new));
        let mut next_old = old.start;
        for block in hunk {
            push_lines(patch, ' ', &old_lines[next_old..block.old.start]);
            push_lines(patch, '-', &old_lines[block.old.clone()]);
            push_lines(patch, '+', &new_lines[block.new.clone()]);
            next_old = block.old.end;
        }
        push_lines(patch, ' ', &old_lines[next_old..old.end]);
    }
}

fn blocks_in_one_hunk(blocks: &[Block], context: usize) -> usize {
    let reach = context.saturating_mul(2);
    let joined = blocks
        .windows(2)
        .take_while(|pair| pair[1].old.start - pair[0].old.end <= reach)
        .count();
    joined + 1
}

fn range(lines: &Range<usize>) -> String {
    let first = if lines.is_empty() {
        lines.start
    } else {
        lines.start + 1
    };
    format!("{first},{}", lines.len())
}

fn push_lines(patch: &mut String, mark: char, lines: &[&str]) {
    for line in lines {
        patch.push(mark);
        patch.push_str(line);
        if !line.ends_with('\n') {
            patch.push_str(NO_NEWLINE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_a_newline_or_a_quote_is_quoted() {
        assert_eq!(quoted("a/", "two\nlines"), "\"a/two\\012lines\"");
        assert_eq!(quoted("b/", "say \"hi\""), "\"b/say \\\"hi\\\"\"");
        assert_eq!(quoted("a/", "café 日本"), "a/café 日本");
    }

    #[test]
    fn no_versions_give_no_patch() {
        assert_eq!(headers(None, None, false), "");
    }
}
