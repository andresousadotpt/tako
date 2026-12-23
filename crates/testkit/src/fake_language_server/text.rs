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
        .map(|start| json!({ "start": start, "end": end_of_the_word(text, &start) }))
}

pub fn declares(text: &str, word: &str, start: &Value) -> bool {
    let is_the_definition =
        definition(text, word).is_some_and(|definition| definition["start"] == *start);
    let line = text.lines().nth(number(&start["line"])).unwrap_or_default();
    is_the_definition || line.starts_with("import ")
}

pub fn end_of_the_word(text: &str, start: &Value) -> Value {
    let length = word_at(text, start).encode_utf16().count();
    json!({
        "line": start["line"],
        "character": number(&start["character"]) + length,
    })
}

const FUNCTION: u32 = 12;
const TRAIT: u32 = 11;
const DECLARATIONS: [(&str, u32); 3] = [
    ("fn ", FUNCTION),
    ("function ", FUNCTION),
    ("trait ", TRAIT),
];

pub fn symbols(text: &str) -> Value {
    let lines: Vec<&str> = text.lines().collect();
    symbols_between(&lines, 0, lines.len())
}

fn symbols_between(lines: &[&str], first: usize, last: usize) -> Value {
    let mut found = Vec::new();
    let mut line = first;
    while line < last {
        let end = (line + 1..last)
            .find(|below| indent(lines[*below]) <= indent(lines[line]))
            .unwrap_or(last);
        if let Some((column, kind)) = declaration(lines[line]) {
            let name: String = lines[line][column..]
                .chars()
                .take_while(|letter| letter.is_alphanumeric() || *letter == '_')
                .collect();
            let start = json!({ "line": line, "character": column });
            let end_of_name = json!({ "line": line, "character": column + name.len() });
            let span = json!({
                "start": { "line": line, "character": indent(lines[line]) },
                "end": { "line": end - 1, "character": lines[end - 1].len() },
            });
            found.push(json!({
                "name": name,
                "kind": kind,
                "range": span,
                "selectionRange": { "start": start, "end": end_of_name },
                "children": symbols_between(lines, line + 1, end),
            }));
        }
        line = end;
    }
    Value::Array(found)
}

fn declaration(line: &str) -> Option<(usize, u32)> {
    DECLARATIONS.iter().find_map(|(keyword, kind)| {
        let start = line.find(keyword)?;
        Some((start + keyword.len(), *kind))
    })
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

pub fn find(text: &str, wanted: &str, skip: usize) -> Option<Value> {
    find_all(text, wanted, skip).into_iter().next()
}

pub fn find_all(text: &str, wanted: &str, skip: usize) -> Vec<Value> {
    let lines = text.lines().enumerate();
    lines
        .flat_map(|(line, content)| {
            content.match_indices(wanted).map(move |(column, _)| {
                let character = content[..column + skip].encode_utf16().count();
                json!({ "line": line, "character": character })
            })
        })
        .collect()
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
    fn a_name_that_is_indented_is_inside_the_one_above() {
        let found = symbols("trait Wait {\n    fn delay();\n}\nfn run() {}\n");
        assert_eq!(found[0]["name"], "Wait");
        assert_eq!(found[0]["children"][0]["name"], "delay");
        assert_eq!(found[1]["name"], "run");
        assert_eq!(found.as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn a_definition_is_the_line_that_declares_the_word() {
        let place = definition("use a;\npub fn delay() {}\n", "delay").unwrap();
        assert_eq!(place["start"], json!({ "line": 1, "character": 7 }));
        assert_eq!(definition("delay()", "delay"), None);
    }
}
