use lsp_types::{Diagnostic, FormattingOptions, NumberOrString};
use tako_protocol::language_server::{Indent, Language};

const SYNTAX_ERROR: &str = "syntax-error";
const SYNTAX_ERROR_PREFIX: &str = "Syntax Error: ";
const TAB_WIDTH: u32 = 4;
const SIGNS: [(&str, &str); 19] = [
    ("SEMICOLON", ";"),
    ("COMMA", ","),
    ("COLON", ":"),
    ("COLON2", "::"),
    ("DOT", "."),
    ("EQ", "="),
    ("PIPE", "|"),
    ("BANG", "!"),
    ("THIN_ARROW", "->"),
    ("FAT_ARROW", "=>"),
    ("L_PAREN", "("),
    ("R_PAREN", ")"),
    ("L_CURLY", "{"),
    ("R_CURLY", "}"),
    ("L_BRACK", "["),
    ("R_BRACK", "]"),
    ("L_ANGLE", "<"),
    ("R_ANGLE", ">"),
    ("AMP", "&"),
];

pub fn runs_a_program(language: Language) -> bool {
    language == Language::Rust
}

pub fn hides_syntax_errors(language: Language) -> bool {
    language == Language::Rust
}

pub fn options(indent: Indent) -> FormattingOptions {
    let (tab_size, insert_spaces) = match indent {
        Indent::Tabs => (TAB_WIDTH, false),
        Indent::Spaces(spaces) => (spaces, true),
    };
    FormattingOptions {
        tab_size,
        insert_spaces,
        ..FormattingOptions::default()
    }
}

pub fn first_syntax_error(problems: &[Diagnostic]) -> Option<String> {
    let is_a_syntax_error = |problem: &&Diagnostic| {
        problem.code == Some(NumberOrString::String(SYNTAX_ERROR.to_string()))
    };
    let first = problems
        .iter()
        .filter(is_a_syntax_error)
        .min_by_key(|problem| problem.range.start)?;
    let message = first.message.trim_start_matches(SYNTAX_ERROR_PREFIX);
    let words: Vec<String> = message.split_whitespace().map(readable).collect();
    let line = first.range.start.line + 1;
    Some(format!("{} on line {line}", words.join(" ")))
}

fn readable(word: &str) -> String {
    let sign = SIGNS.iter().find(|(name, _)| *name == word);
    sign.map_or_else(|| word.to_string(), |(_, sign)| format!("“{sign}”"))
}

#[cfg(test)]
mod tests {
    use lsp_types::{Position, Range};

    use super::*;

    fn problem(line: u32, code: &str, message: &str) -> Diagnostic {
        Diagnostic {
            range: Range::new(Position::new(line, 0), Position::new(line, 1)),
            code: Some(NumberOrString::String(code.to_string())),
            message: message.to_string(),
            ..Diagnostic::default()
        }
    }

    #[test]
    fn the_first_syntax_error_says_why_rust_code_cant_be_formatted() {
        let problems = [
            problem(20, SYNTAX_ERROR, "Syntax Error: expected an item"),
            problem(14, SYNTAX_ERROR, "Syntax Error: expected SEMICOLON"),
            problem(2, "unused_variables", "unused variable"),
        ];
        let first = first_syntax_error(&problems);
        assert_eq!(first.as_deref(), Some("expected “;” on line 15"));
        let first = first_syntax_error(&problems[..1]);
        assert_eq!(first.as_deref(), Some("expected an item on line 21"));
        assert_eq!(first_syntax_error(&problems[2..]), None);
    }

    #[test]
    fn the_indent_is_the_files_own() {
        let spaces = options(Indent::Spaces(2));
        assert_eq!((spaces.tab_size, spaces.insert_spaces), (2, true));
        assert!(!options(Indent::Tabs).insert_spaces);
    }
}
