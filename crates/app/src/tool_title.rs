use std::path::Path;

use tako_app::transcript::ToolEntry;

use crate::labels;

const QUOTES: [char; 3] = ['`', '"', '\''];

pub fn without_shown_paths(tool: &ToolEntry, worktree: &Path) -> String {
    let paths: Vec<String> = tool
        .locations
        .iter()
        .flat_map(|location| {
            [
                location.path.display().to_string(),
                labels::relative(&location.path, worktree),
            ]
        })
        .filter(|path| !path.is_empty())
        .collect();
    without_paths(&tool.title, &paths)
}

fn without_paths(title: &str, paths: &[String]) -> String {
    let (text, note) = split_note(title);
    let mut rest = text;
    while let Some(shorter) = paths.iter().find_map(|path| without_last(rest, path)) {
        rest = shorter;
    }
    if paths.iter().any(|path| rest.contains(path.as_str())) {
        return title.to_string();
    }
    format!("{rest}{note}").trim().to_string()
}

fn split_note(title: &str) -> (&str, &str) {
    let note = title
        .rfind(" (")
        .filter(|start| title.ends_with(')') && !title[start + 2..title.len() - 1].contains(')'));
    title.split_at(note.unwrap_or(title.len()))
}

fn without_last<'a>(text: &'a str, path: &str) -> Option<&'a str> {
    let text = text.trim_end();
    let quote = text.chars().last().filter(|last| QUOTES.contains(last));
    let inside = quote.map_or(text, |quote| &text[..text.len() - quote.len_utf8()]);
    let before = inside
        .strip_suffix(path)
        .or_else(|| without_line(inside).strip_suffix(path))?;
    let before = match quote {
        Some(quote) => before.strip_suffix(quote)?,
        None => before,
    };
    let starts_a_word = before.is_empty() || before.ends_with([' ', ',']);
    starts_a_word.then(|| before.trim_end_matches([' ', ',']))
}

fn without_line(text: &str) -> &str {
    match text.rsplit_once(':') {
        Some((before, line)) if line.parse::<u32>().is_ok() => before,
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NET: &str = "/work/api/lib/net.ts";

    fn cut(title: &str) -> String {
        let paths = [NET, "lib/net.ts", "/work/api/lib/time.ts", "lib/time.ts"];
        without_paths(title, &paths.map(str::to_string))
    }

    #[test]
    fn a_path_at_the_end_is_cut() {
        assert_eq!(cut("Read lib/net.ts"), "Read");
        assert_eq!(cut("Read /work/api/lib/net.ts"), "Read");
        assert_eq!(cut("Edit `lib/net.ts`"), "Edit");
        assert_eq!(cut("Read lib/net.ts:6"), "Read");
        assert_eq!(cut("Read lib/net.ts, lib/time.ts"), "Read");
        assert_eq!(cut("Search withRetry in lib/net.ts"), "Search withRetry in");
        assert_eq!(cut("lib/net.ts"), "");
    }

    #[test]
    fn a_note_after_the_path_stays() {
        assert_eq!(cut("Read lib/net.ts (1 - 50)"), "Read (1 - 50)");
    }

    #[test]
    fn a_title_that_needs_its_paths_stays_whole() {
        for title in [
            "Move lib/net.ts to lib/time.ts",
            "cat lib/net.ts | head",
            "Read packages/web/lib/net.ts",
            "Read lib/net.tsx",
            "Edit `lib/net.ts",
            "Read files",
        ] {
            assert_eq!(cut(title), title);
        }
    }

    #[test]
    fn a_title_with_no_paths_to_cut_stays_whole() {
        assert_eq!(without_paths("Read é (ü)", &[]), "Read é (ü)");
    }
}
