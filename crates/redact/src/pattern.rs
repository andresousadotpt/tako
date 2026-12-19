use regex::bytes::{Regex, RegexBuilder, RegexSet, RegexSetBuilder};

pub fn regex(pattern: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(&escape_plain_braces(pattern))
        .unicode(false)
        .build()
}

pub fn set<'p>(patterns: impl IntoIterator<Item = &'p str>) -> Result<RegexSet, regex::Error> {
    RegexSetBuilder::new(patterns.into_iter().map(escape_plain_braces))
        .unicode(false)
        .build()
}

fn escape_plain_braces(pattern: &str) -> String {
    let mut escaped = String::with_capacity(pattern.len());
    let mut characters = pattern.char_indices();
    while let Some((index, character)) = characters.next() {
        match character {
            '\\' => {
                escaped.push(character);
                if let Some((_, next)) = characters.next() {
                    escaped.push(next);
                }
            }
            '{' if !starts_a_count(&pattern[index..]) => escaped.push_str("\\{"),
            _ => escaped.push(character),
        }
    }
    escaped
}

fn starts_a_count(text: &str) -> bool {
    let Some(inside) = text.strip_prefix('{').and_then(|rest| rest.split_once('}')) else {
        return false;
    };
    let (low, high) = inside.0.split_once(',').unwrap_or((inside.0, "0"));
    is_number(low) && (high.is_empty() || is_number(high))
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_count() {
        assert_eq!(escape_plain_braces("a{2}b{1,}c{0,50}"), "a{2}b{1,}c{0,50}");
    }

    #[test]
    fn escapes_a_plain_brace() {
        assert_eq!(
            escape_plain_braces(r"^\${(?:[a-z_]+)}$"),
            r"^\$\{(?:[a-z_]+)}$"
        );
        assert_eq!(escape_plain_braces("import {a}"), r"import \{a}");
    }

    #[test]
    fn leaves_an_escaped_brace() {
        assert_eq!(escape_plain_braces(r"\{\d{0,2}}"), r"\{\d{0,2}}");
    }

    #[test]
    fn go_style_braces_compile() {
        assert!(regex(r"^\$(?:\d+|{\d+})$").unwrap().is_match(b"${12}"));
        assert!(
            regex(r"['\x22]?\$?{{[^}]+}}")
                .unwrap()
                .is_match(b"{{ name }}")
        );
    }
}
