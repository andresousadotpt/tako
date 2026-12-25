use serde_json::{Value, json};

const TYPES: [&str; 3] = ["class", "variable", "function"];
const CLASS: usize = 0;
const VARIABLE: usize = 1;
const FUNCTION: usize = 2;
const READ_ONLY: u32 = 1;

pub fn provider() -> Value {
    json!({
        "legend": { "tokenTypes": TYPES, "tokenModifiers": ["readonly"] },
        "range": true,
        "full": true,
    })
}

pub fn colors(text: &str, range: &Value) -> Value {
    let line_of = |end: &str| range[end]["line"].as_u64().unwrap_or_default() as usize;
    let (first, last) = (line_of("start"), line_of("end"));
    let lines = text.split('\n').enumerate();
    let asked = lines.filter(|(line, _)| (first..=last).contains(line));
    let mut data = Vec::new();
    let mut before = (0, 0);
    for (line, text) in asked {
        for (start, name) in names(text) {
            let (kind, modifiers) = kind_of(name, &text[start + name.len()..]);
            let character = utf16_length(&text[..start]);
            let from = if line == before.0 { before.1 } else { 0 };
            data.extend([line - before.0, character - from, utf16_length(name), kind]);
            data.push(modifiers as usize);
            before = (line, character);
        }
    }
    json!({ "data": data })
}

fn names(line: &str) -> impl Iterator<Item = (usize, &str)> {
    let is_part = |character: char| character.is_alphanumeric() || character == '_';
    let words = line.split(move |character| !is_part(character));
    words
        .filter(|word| word.starts_with(char::is_alphabetic))
        .map(|word| (word.as_ptr() as usize - line.as_ptr() as usize, word))
}

fn kind_of(name: &str, after: &str) -> (usize, u32) {
    if after.starts_with('(') {
        (FUNCTION, 0)
    } else if !name.contains(char::is_lowercase) {
        (VARIABLE, READ_ONLY)
    } else if name.starts_with(char::is_uppercase) {
        (CLASS, 0)
    } else {
        (VARIABLE, 0)
    }
}

fn utf16_length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}
