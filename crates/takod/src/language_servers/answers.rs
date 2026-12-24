use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::{
    Diagnostic, DiagnosticSeverity, Hover, HoverContents, MarkedString, NumberOrString, Url,
};
use tako_protocol::language_server::{MAX_PROBLEMS, Problem, Severity};

use super::documents::to_place;

const FILE: &str = "file";
const LONGEST_MESSAGE: usize = 1_000;
const LONGEST_CODE: usize = 100;
const LONGEST_HOVER: usize = 100_000;
const LONGEST_PART: usize = 2_000;
const HEADING: &str = "#";
const CODE_BLOCK: &str = "```";
const BIGGEST_FILE: u64 = 20 * 1024 * 1024;

pub fn file_path(url: &Url) -> Option<PathBuf> {
    (url.scheme() == FILE)
        .then(|| url.to_file_path().ok())
        .flatten()
}

pub fn text_on_disk(path: &Path) -> Arc<str> {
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

pub fn first_part(docs: &str) -> String {
    let lines = docs.trim().lines().map(str::trim);
    let text = lines.take_while(|line| {
        !line.is_empty() && !line.starts_with(HEADING) && !line.starts_with(CODE_BLOCK)
    });
    let text = text.collect::<Vec<_>>().join(" ");
    shortened(&text, LONGEST_PART)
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
            code: diagnostic.code.map(code),
        })
        .collect();
    problems.sort_by_key(|problem| (problem.start, problem.severity));
    problems
}

fn code(code: NumberOrString) -> String {
    match code {
        NumberOrString::Number(number) => number.to_string(),
        NumberOrString::String(name) => shortened(&name, LONGEST_CODE),
    }
}

fn severity(severity: Option<DiagnosticSeverity>) -> Severity {
    match severity {
        Some(DiagnosticSeverity::WARNING) => Severity::Warning,
        Some(DiagnosticSeverity::INFORMATION) => Severity::Info,
        Some(DiagnosticSeverity::HINT) => Severity::Hint,
        _ => Severity::Error,
    }
}

pub fn shortened(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::{LanguageString, MarkupContent, MarkupKind, Position, Range};

    use super::*;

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
    fn the_first_part_of_the_docs_is_one_paragraph() {
        let docs = "\nMakes a [`Duration`](https://example.com)\nfrom seconds.\n\n# Examples\n";
        assert_eq!(
            first_part(docs),
            "Makes a [`Duration`](https://example.com) from seconds."
        );
        assert_eq!(first_part("Waits.\n```rust\nwait()\n```"), "Waits.");
        assert_eq!(first_part("# Panics"), "");
        let long = first_part(&"word ".repeat(LONGEST_PART));
        assert_eq!(long.chars().count(), LONGEST_PART + 1);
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

    #[test]
    fn a_problem_keeps_its_code() {
        let code_of = |code| {
            let diagnostic = Diagnostic {
                code,
                ..Diagnostic::default()
            };
            problems(vec![diagnostic], "")[0].code.clone()
        };
        let named = NumberOrString::String("unused_imports".to_string());
        assert_eq!(code_of(Some(named)).as_deref(), Some("unused_imports"));
        let number = code_of(Some(NumberOrString::Number(2339)));
        assert_eq!(number.as_deref(), Some("2339"));
        assert_eq!(code_of(None), None);
    }
}
