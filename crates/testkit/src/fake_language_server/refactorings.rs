use serde_json::{Value, json};

use super::text::{offset, word_at};

const REFACTOR_EXTRACT: &str = "refactor.extract";
const NEW_NAME: &str = "var_name";
const MODULE: &str = "mod ";
const END: &str = "\n}\n";

pub const EXTRACT: &str = "Extract into variable";
pub const MOVE_TO_A_FILE: &str = "Extract module to file";

pub fn refactorings(uri: &str, text: &str, range: &Value) -> Vec<Value> {
    let action = |title: &str| {
        let data = json!({ "uri": uri, "range": range, "text": text });
        json!({ "title": title, "kind": REFACTOR_EXTRACT, "data": data })
    };
    let has_text = range["start"] != range["end"];
    let is_on_a_module = line_of(text, range).starts_with(MODULE);
    let found = [
        (has_text, EXTRACT),
        (is_on_a_module && !has_text, MOVE_TO_A_FILE),
    ];
    let found = found.into_iter().filter(|(is_here, _)| *is_here);
    found.map(|(_, title)| action(title)).collect()
}

pub fn edit_of(title: &str, data: &Value) -> Option<Value> {
    let uri = data["uri"].as_str()?;
    let (text, range) = (data["text"].as_str()?, &data["range"]);
    match title {
        EXTRACT => Some(extract(uri, text, range)),
        MOVE_TO_A_FILE => move_to_a_file(uri, text, range),
        _ => None,
    }
}

fn line_of<'a>(text: &'a str, range: &Value) -> &'a str {
    let line = range["start"]["line"].as_u64().unwrap_or_default();
    let line = text.lines().nth(usize::try_from(line).unwrap_or_default());
    line.unwrap_or_default()
}

fn extract(uri: &str, text: &str, range: &Value) -> Value {
    let taken = &text[offset(text, &range["start"])..offset(text, &range["end"])];
    let line = line_of(text, range);
    let indent = &line[..line.len() - line.trim_start().len()];
    let above = json!({ "line": range["start"]["line"], "character": 0 });
    let above = json!({ "start": above, "end": above });
    json!({ "changes": { uri: [
        { "range": above, "newText": format!("{indent}let {NEW_NAME} = {taken};\n") },
        { "range": range, "newText": NEW_NAME },
    ] } })
}

fn move_to_a_file(uri: &str, text: &str, range: &Value) -> Option<Value> {
    let start = json!({ "line": range["start"]["line"], "character": 0 });
    let first = offset(text, &start);
    let module = &text[first..];
    let name = word_at(
        text,
        &json!({ "line": start["line"], "character": MODULE.len() }),
    );
    let inside = module.split_once("{\n")?.1.split_once(END)?.0;
    let length = module.find(END)? + END.len();
    let lines = module[..length].matches('\n').count() as u64;
    let end = json!({ "line": start["line"].as_u64()? + lines, "character": 0 });
    let new = format!("{}/{name}.rs", uri.rsplit_once('/')?.0);
    let nowhere = json!({ "line": 0, "character": 0 });
    let nowhere = json!({ "start": nowhere, "end": nowhere });
    Some(json!({ "documentChanges": [
        { "kind": "create", "uri": new },
        {
            "textDocument": { "uri": new, "version": null },
            "edits": [{ "range": nowhere, "newText": format!("{inside}\n") }],
        },
        {
            "textDocument": { "uri": uri, "version": null },
            "edits": [{
                "range": { "start": start, "end": end },
                "newText": format!("{MODULE}{name};\n"),
            }],
        },
    ] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_moves_to_its_own_file() {
        let text = "fn a() {}\nmod time {\nfn b() {}\n}\n";
        let place = json!({ "line": 1, "character": 5 });
        let range = json!({ "start": place, "end": place });
        let found = refactorings("file:///src/lib.rs", text, &range);
        assert_eq!(found[0]["title"], MOVE_TO_A_FILE);
        let edit = edit_of(MOVE_TO_A_FILE, &found[0]["data"]).unwrap();
        let changes = &edit["documentChanges"];
        assert_eq!(changes[0]["uri"], "file:///src/time.rs");
        assert_eq!(changes[1]["edits"][0]["newText"], "fn b() {}\n");
        assert_eq!(changes[2]["edits"][0]["range"]["end"]["line"], 4);
    }
}
