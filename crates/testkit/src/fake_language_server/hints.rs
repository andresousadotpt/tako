use serde_json::{Value, json};

use super::HINT_WITH_A_LINE_BREAK;

const TYPE: u8 = 1;
const PARAMETER: u8 = 2;
const DECLARES: &str = "let ";

pub fn hints(text: &str) -> Value {
    let lines = text.split('\n').enumerate();
    lines
        .flat_map(|(line, text)| hints_of_a_line(line, text))
        .collect()
}

fn hints_of_a_line(line: usize, text: &str) -> Vec<Value> {
    let at = |byte: usize| {
        let character: usize = text[..byte].chars().map(char::len_utf16).sum();
        json!({ "line": line, "character": character })
    };
    let mut hints = Vec::new();
    if let Some(start) = text.find(DECLARES) {
        let name = &text[start + DECLARES.len()..];
        let end = name.find([' ', ';']).unwrap_or(name.len());
        let label = if name.starts_with(HINT_WITH_A_LINE_BREAK) {
            ": {\n  a: number }"
        } else {
            ": number"
        };
        hints.push(json!({
            "position": at(start + DECLARES.len() + end),
            "label": label,
            "kind": TYPE,
        }));
    }
    if let Some(open) = text.find('(')
        && !text[open + 1..].starts_with(')')
    {
        hints.push(json!({
            "position": at(open + 1),
            "label": [{ "value": "first" }, { "value": ":" }],
            "kind": PARAMETER,
            "paddingRight": true,
        }));
    }
    if text == "}" {
        hints.push(json!({ "position": at(1), "label": "fn main", "paddingLeft": true }));
    }
    hints
}
