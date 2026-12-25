use std::sync::Arc;

use lsp_types::request::SemanticTokensRangeRequest;
use lsp_types::{
    Position, SemanticToken, SemanticTokensLegend, SemanticTokensRangeParams,
    SemanticTokensRangeResult, TextDocumentIdentifier,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{ColoredName, LineRange, MAX_COLORS, NameKind, TextSpan};

use super::asked_lines::{at_most, range_of};
use super::documents::Lines;
use super::running::{Answer, Ask, Gone, Request, blocking, or_error};

const FROM_THE_LANGUAGE: &str = "defaultLibrary";
const READ_ONLY: &str = "readonly";
const CALLABLE: &str = "callable";

struct Token<'a> {
    kind: &'a str,
    modifiers: Vec<&'a str>,
    name: &'a str,
}

impl Token<'_> {
    fn is(&self, modifier: &str) -> bool {
        self.modifiers.contains(&modifier)
    }

    fn shown_as(&self) -> Option<NameKind> {
        match self.kind {
            "class" | "enum" | "interface" | "struct" | "type" | "typeParameter" | "typeAlias"
            | "builtinType" | "union" => Some(NameKind::Type),
            "const" | "constParameter" | "enumMember" | "static" => Some(NameKind::Constant),
            "function" | "macro" | "method" | "procMacro" => Some(NameKind::Function),
            "variable" if self.is(FROM_THE_LANGUAGE) && starts_with_a_capital(self.name) => {
                Some(NameKind::Type)
            }
            "variable" if self.is(READ_ONLY) && is_in_capitals(self.name) => {
                Some(NameKind::Constant)
            }
            "variable" if self.is(CALLABLE) => Some(NameKind::Function),
            _ => None,
        }
    }
}

fn starts_with_a_capital(name: &str) -> bool {
    name.starts_with(char::is_uppercase)
}

fn is_in_capitals(name: &str) -> bool {
    starts_with_a_capital(name) && !name.contains(char::is_lowercase)
}

fn is_a_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_alphabetic() || matches!(first, '_' | '$' | '#'))
}

fn modifiers(legend: &SemanticTokensLegend, bits: u32) -> Vec<&str> {
    let names = legend.token_modifiers.iter().take(u32::BITS as usize);
    names
        .enumerate()
        .filter(|(bit, _)| bits >> bit & 1 == 1)
        .map(|(_, name)| name.as_str())
        .collect()
}

fn colored(
    found: Vec<SemanticToken>,
    legend: &SemanticTokensLegend,
    asked: LineRange,
    text: &str,
) -> Vec<ColoredName> {
    let lines = Lines::of(text);
    let mut at = Position::default();
    let names = found.into_iter().filter_map(|token| {
        if token.delta_line > 0 {
            at.character = 0;
        }
        at.line = at.line.saturating_add(token.delta_line);
        at.character = at.character.saturating_add(token.delta_start);
        let end = Position::new(at.line, at.character.saturating_add(token.length));
        let span = TextSpan {
            start: lines.place(at)?,
            end: lines.place(end)?,
        };
        let name = lines.on_one_line(span).filter(|name| is_a_name(name))?;
        let token = Token {
            kind: legend.token_types.get(token.token_type as usize)?.as_str(),
            modifiers: modifiers(legend, token.token_modifiers_bitset),
            name,
        };
        let kind = token.shown_as()?;
        asked
            .contains(at.line)
            .then_some(ColoredName { span, kind })
    });
    names.take(MAX_COLORS).collect()
}

impl Request {
    pub(super) async fn colors(
        self,
        lines: LineRange,
        ask: &Ask,
        text_document: TextDocumentIdentifier,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let Some(legend) = self.client.color_legend() else {
            return Ok(Ok(Answer::Colors(Vec::new())));
        };
        let asked = at_most(lines);
        let params = SemanticTokensRangeParams {
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
            text_document,
            range: range_of(asked, &ask.document.text),
        };
        let answer = self.client.request::<SemanticTokensRangeRequest>(params);
        let found = match or_error(answer.await)? {
            Ok(Some(SemanticTokensRangeResult::Tokens(tokens))) => tokens.data,
            Ok(Some(SemanticTokensRangeResult::Partial(tokens))) => tokens.data,
            Ok(None) => Vec::new(),
            Err(error) => return Ok(Err(error)),
        };
        let text = Arc::clone(&ask.document.text);
        let names = move || Answer::Colors(colored(found, &legend, asked, &text));
        Ok(blocking(names).await)
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::{SemanticTokenModifier, SemanticTokenType};
    use tako_protocol::language_server::TextPlace;

    use super::*;

    const EVERY_LINE: LineRange = LineRange { first: 0, last: 9 };

    fn legend(kind: &'static str) -> SemanticTokensLegend {
        SemanticTokensLegend {
            token_types: vec![SemanticTokenType::new(kind)],
            token_modifiers: [READ_ONLY, FROM_THE_LANGUAGE, CALLABLE]
                .map(SemanticTokenModifier::new)
                .to_vec(),
        }
    }

    fn token(delta_line: u32, delta_start: u32, length: u32, modifiers: u32) -> SemanticToken {
        SemanticToken {
            delta_line,
            delta_start,
            length,
            token_type: 0,
            token_modifiers_bitset: modifiers,
        }
    }

    fn kind_of(name: &str, kind: &'static str, modifiers: u32) -> Option<NameKind> {
        let whole = token(0, 0, name.len() as u32, modifiers);
        let found = colored(vec![whole], &legend(kind), EVERY_LINE, name);
        found.first().map(|name| name.kind)
    }

    #[test]
    fn names_get_a_color_from_what_the_server_calls_them() {
        assert_eq!(kind_of("Duration", "struct", 0), Some(NameKind::Type));
        assert_eq!(kind_of("u32", "builtinType", 0), Some(NameKind::Type));
        assert_eq!(kind_of("Slow", "enumMember", 0), Some(NameKind::Constant));
        assert_eq!(kind_of("COUNT", "static", 0), Some(NameKind::Constant));
        assert_eq!(kind_of("retry", "method", 0), Some(NameKind::Function));
        for left_out in ["namespace", "parameter", "property", "keyword", "newer"] {
            assert_eq!(kind_of("name", left_out, 0), None, "{left_out}");
        }
    }

    #[test]
    fn a_variable_is_a_constant_only_when_its_name_is_in_capitals() {
        let read_only = 1;
        let constant = Some(NameKind::Constant);
        assert_eq!(kind_of("MAX_DELAY", "variable", read_only), constant);
        assert_eq!(kind_of("wait", "variable", read_only), None);
        assert_eq!(kind_of("MAX_DELAY", "variable", 0), None);
    }

    #[test]
    fn a_variable_of_the_language_can_be_a_type() {
        let from_the_language = 2;
        for name in ["Math", "JSON"] {
            let kind = kind_of(name, "variable", from_the_language);
            assert_eq!(kind, Some(NameKind::Type), "{name}");
        }
        assert_eq!(kind_of("console", "variable", from_the_language), None);
    }

    #[test]
    fn a_variable_you_can_call_is_a_function() {
        assert_eq!(kind_of("of", "variable", 4), Some(NameKind::Function));
    }

    #[test]
    fn a_sign_has_no_color() {
        assert_eq!(kind_of("!", "macro", 0), None);
        assert_eq!(kind_of("\"", "macro", 0), None);
    }

    #[test]
    fn places_add_up_and_count_in_bytes() {
        let text = "/* 🐙 */ retry(retry)\nretry()\n";
        let found = vec![token(0, 9, 5, 0), token(0, 6, 5, 0), token(1, 0, 5, 0)];
        let names = colored(found.clone(), &legend("function"), EVERY_LINE, text);
        let place = |line, column| TextPlace { line, column };
        let spans: Vec<_> = names
            .iter()
            .map(|name| (name.span.start, name.span.end))
            .collect();
        assert_eq!(
            spans,
            [
                (place(0, 11), place(0, 16)),
                (place(0, 17), place(0, 22)),
                (place(1, 0), place(1, 5)),
            ]
        );
        let second = LineRange { first: 1, last: 1 };
        let names = colored(found, &legend("function"), second, text);
        assert_eq!(names.len(), 1);
        assert_eq!(names[0].span.start, place(1, 0));
    }

    #[test]
    fn a_wrong_token_is_left_out() {
        let text = "retry()\n";
        let unknown = SemanticToken {
            token_type: 7,
            ..token(0, 0, 5, 0)
        };
        let wrong = vec![
            unknown,
            token(u32::MAX, 0, 5, 0),
            token(u32::MAX, u32::MAX, 5, 0),
        ];
        assert!(colored(wrong, &legend("function"), EVERY_LINE, text).is_empty());
    }

    #[test]
    fn too_many_names_are_cut() {
        let text = "a ".repeat(MAX_COLORS + 1);
        let next = (0..MAX_COLORS).map(|_| token(0, 2, 1, 0));
        let found = std::iter::once(token(0, 0, 1, 0)).chain(next).collect();
        let names = colored(found, &legend("function"), EVERY_LINE, &text);
        assert_eq!(names.len(), MAX_COLORS);
    }
}
