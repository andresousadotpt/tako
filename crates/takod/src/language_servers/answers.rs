use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::{
    Diagnostic, DiagnosticSeverity, GotoDefinitionResponse, Hover, HoverContents, Location,
    MarkedString, Url,
};
use tako_protocol::language_server::{FilePlace, MAX_PROBLEMS, Problem, Severity};

use super::documents::to_place;

const FILE: &str = "file";
const MOST_PLACES: usize = 1_000;
const LONGEST_MESSAGE: usize = 1_000;
const LONGEST_HOVER: usize = 100_000;
const BIGGEST_FILE: u64 = 20 * 1024 * 1024;

pub fn places(
    answer: Option<GotoDefinitionResponse>,
    text_of: impl Fn(&Path) -> Option<Arc<str>>,
    shown_path: impl Fn(&Path) -> PathBuf,
) -> Vec<FilePlace> {
    locations(answer)
        .into_iter()
        .take(MOST_PLACES)
        .filter_map(|location| {
            let path = file_path(&location.uri)?;
            let text = text_of(&path).unwrap_or_else(|| text_on_disk(&path));
            Some(FilePlace {
                at: to_place(&text, location.range.start),
                path: shown_path(&path),
            })
        })
        .collect()
}

pub fn file_path(url: &Url) -> Option<PathBuf> {
    (url.scheme() == FILE)
        .then(|| url.to_file_path().ok())
        .flatten()
}

fn locations(answer: Option<GotoDefinitionResponse>) -> Vec<Location> {
    match answer {
        None => Vec::new(),
        Some(GotoDefinitionResponse::Scalar(location)) => vec![location],
        Some(GotoDefinitionResponse::Array(locations)) => locations,
        Some(GotoDefinitionResponse::Link(links)) => links
            .into_iter()
            .map(|link| Location::new(link.target_uri, link.target_selection_range))
            .collect(),
    }
}

fn text_on_disk(path: &Path) -> Arc<str> {
    let is_small_file = fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= BIGGEST_FILE);
    let bytes = is_small_file.then(|| fs::read(path).ok()).flatten();
    Arc::from(String::from_utf8_lossy(&bytes.unwrap_or_default()))
}

pub fn hover_text(answer: Option<Hover>) -> Option<String> {
    let text = match answer?.contents {
        HoverContents::Scalar(marked) => markdown(marked),
        HoverContents::Array(marked) => {
            let parts: Vec<String> = marked.into_iter().map(markdown).collect();
            parts.join("\n\n")
        }
        HoverContents::Markup(markup) => markup.value,
    };
    let text = shortened(text.trim(), LONGEST_HOVER);
    (!text.is_empty()).then_some(text)
}

fn markdown(marked: MarkedString) -> String {
    match marked {
        MarkedString::String(text) => text,
        MarkedString::LanguageString(code) => {
            format!("```{}\n{}\n```", code.language, code.value)
        }
    }
}

pub fn problems(mut diagnostics: Vec<Diagnostic>, text: &str) -> Vec<Problem> {
    diagnostics.sort_by_key(|diagnostic| severity(diagnostic.severity));
    diagnostics.truncate(MAX_PROBLEMS);
    let mut problems: Vec<Problem> = diagnostics
        .into_iter()
        .map(|diagnostic| Problem {
            start: to_place(text, diagnostic.range.start),
            end: to_place(text, diagnostic.range.end),
            severity: severity(diagnostic.severity),
            message: shortened(&diagnostic.message, LONGEST_MESSAGE),
        })
        .collect();
    problems.sort_by_key(|problem| (problem.start, problem.severity));
    problems
}

fn severity(severity: Option<DiagnosticSeverity>) -> Severity {
    match severity {
        Some(DiagnosticSeverity::WARNING) => Severity::Warning,
        Some(DiagnosticSeverity::INFORMATION) => Severity::Info,
        Some(DiagnosticSeverity::HINT) => Severity::Hint,
        _ => Severity::Error,
    }
}

fn shortened(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::{LanguageString, MarkupContent, MarkupKind, Position, Range};
    use tako_protocol::language_server::TextPlace;

    use super::*;

    fn location(path: &Path, line: u32, character: u32) -> Location {
        let at = Position::new(line, character);
        Location::new(Url::from_file_path(path).unwrap(), Range::new(at, at))
    }

    fn same(path: &Path) -> PathBuf {
        path.to_path_buf()
    }

    #[test]
    fn a_place_counts_bytes_in_the_text_you_have_open_or_the_one_on_disk() {
        let folder = tempfile::tempdir().unwrap();
        let on_disk = folder.path().join("disk.rs");
        let open = folder.path().join("open.rs");
        fs::write(&on_disk, "\n🐙 a").unwrap();
        fs::write(&open, "old").unwrap();
        let answer = GotoDefinitionResponse::Array(vec![
            location(&on_disk, 1, 3),
            location(&open, 0, 2),
            location(&folder.path().join("gone.rs"), 4, 2),
        ]);
        let text_of = |path: &Path| (path == open).then(|| Arc::from("é a"));
        let columns: Vec<TextPlace> = places(Some(answer), text_of, same)
            .into_iter()
            .map(|place| place.at)
            .collect();
        let place = |line, column| TextPlace { line, column };
        assert_eq!(columns, [place(1, 5), place(0, 3), place(4, 0)]);
    }

    #[test]
    fn a_place_that_isnt_a_file_is_left_out() {
        let at = Range::default();
        let answer = Location::new(Url::parse("bundled:///lib.d.ts").unwrap(), at);
        let found = places(Some(GotoDefinitionResponse::Scalar(answer)), |_| None, same);
        assert!(found.is_empty());
        assert!(places(None, |_| None, same).is_empty());
    }

    #[test]
    fn a_hover_is_markdown() {
        let code = MarkedString::LanguageString(LanguageString {
            language: "rust".to_string(),
            value: "fn a()".to_string(),
        });
        let hover = |contents| {
            hover_text(Some(Hover {
                contents,
                range: None,
            }))
        };
        let parts = vec![code, MarkedString::String("Docs".to_string())];
        assert_eq!(
            hover(HoverContents::Array(parts)),
            Some("```rust\nfn a()\n```\n\nDocs".to_string())
        );
        let empty = MarkupContent {
            kind: MarkupKind::Markdown,
            value: " \n".to_string(),
        };
        assert_eq!(hover(HoverContents::Markup(empty)), None);
        assert_eq!(hover_text(None), None);
    }

    #[test]
    fn problems_come_in_order_and_errors_win_when_there_are_too_many() {
        let problem = |line, severity| Diagnostic {
            range: Range::new(Position::new(line, 0), Position::new(line, 1)),
            severity: Some(severity),
            message: "é".repeat(LONGEST_MESSAGE + 1),
            ..Diagnostic::default()
        };
        let count = u32::try_from(MAX_PROBLEMS).unwrap();
        let mut found: Vec<Diagnostic> = (0..count)
            .map(|line| problem(line, DiagnosticSeverity::HINT))
            .collect();
        found.push(problem(count, DiagnosticSeverity::ERROR));
        let problems = problems(found, &"a\n".repeat(MAX_PROBLEMS + 1));
        assert_eq!(problems.len(), MAX_PROBLEMS);
        assert_eq!(problems.last().unwrap().severity, Severity::Error);
        assert!(problems.is_sorted_by_key(|problem| problem.start));
        let length = problems[0].message.chars().count();
        assert_eq!(length, LONGEST_MESSAGE + 1);
    }
}
