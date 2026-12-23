use serde_json::{Value, json};

pub fn apply(text: &mut String, change: &Value) {
    let new = change["text"].as_str().unwrap_or_default();
    match change.get("range") {
        Some(range) => {
            let start = offset(text, &range["start"]);
            let end = offset(text, &range["end"]);
            text.replace_range(start..end, new);
        }
        None => *text = new.to_string(),
    }
}

fn offset(text: &str, position: &Value) -> usize {
    let line = number(&position["line"]);
    let line_start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let mut units = number(&position["character"]);
    for (index, character) in text[line_start..].char_indices() {
        if units == 0 {
            return line_start + index;
        }
        units -= character.len_utf16();
    }
    text.len()
}

fn number(value: &Value) -> usize {
    usize::try_from(value.as_u64().unwrap_or_default()).unwrap_or(usize::MAX)
}

pub fn word_at(text: &str, position: &Value) -> String {
    let at = offset(text, position);
    let is_part = |character: char| character.is_alphanumeric() || character == '_';
    let before: String = text[..at]
        .chars()
        .rev()
        .take_while(|character| is_part(*character))
        .collect();
    let after = text[at..]
        .chars()
        .take_while(|character| is_part(*character));
    before.chars().rev().chain(after).collect()
}

pub fn definition(text: &str, word: &str) -> Option<Value> {
    ["fn ", "function ", "const "]
        .iter()
        .find_map(|keyword| find(text, &format!("{keyword}{word}"), keyword.len()))
        .map(|start| json!({ "start": start, "end": start }))
}

pub fn find(text: &str, wanted: &str, skip: usize) -> Option<Value> {
    text.lines().enumerate().find_map(|(line, content)| {
        let column = content.find(wanted)? + skip;
        let character = content[..column].encode_utf16().count();
        Some(json!({ "line": line, "character": character }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_and_a_word_count_in_utf16_units() {
        let mut text = "é\n🐙 delay\n".to_string();
        let position = |line, character| json!({ "line": line, "character": character });
        let range = json!({ "start": position(1, 0), "end": position(1, 2) });
        apply(&mut text, &json!({ "range": range, "text": "🐙🐙" }));
        assert_eq!(text, "é\n🐙🐙 delay\n");
        assert_eq!(word_at(&text, &position(1, 7)), "delay");
    }

    #[test]
    fn a_definition_is_the_line_that_declares_the_word() {
        let place = definition("use a;\npub fn delay() {}\n", "delay").unwrap();
        assert_eq!(place["start"], json!({ "line": 1, "character": 7 }));
        assert_eq!(definition("delay()", "delay"), None);
    }
}
