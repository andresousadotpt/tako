use serde_json::{Value, json};

use super::refactorings::{edit_of, refactorings};
use super::text::{end_of_the_word, find_all};
use super::{CANT_FORMAT, FIXED, NAME_ELSEWHERE, PROBLEM, SYNTAX_ERROR_CODE};

const QUICK_FIX: &str = "quickfix";
const REFACTOR: &str = "refactor";
const ORGANIZE_IMPORTS: &str = "source.organizeImports";
const IMPORT: &str = "import ";

pub const FIX: &str = "Fix the problem";
pub const FIX_IN_ANOTHER_FILE: &str = "Fix it in two files";
pub const FIX_OUTSIDE: &str = "Fix it outside";
pub const FIX_WITH_A_COMMAND: &str = "Fix it with a command";
pub const COMMAND: &str = "server.run";

const OUTSIDE: &str = "file:///elsewhere/src/lib.rs";

pub fn actions(uri: &str, text: &str, params: &Value, resolves_later: bool) -> Value {
    let kinds = params["context"]["only"].as_array();
    let wants = |kind: &str| kinds.is_some_and(|kinds| kinds.iter().any(|wanted| wanted == kind));
    if wants(ORGANIZE_IMPORTS) {
        return organize_imports(uri, text);
    }
    let has_problems = params["context"]["diagnostics"] != json!([]);
    if !wants(QUICK_FIX) || (!resolves_later && !has_problems) {
        return json!([]);
    }
    let line = &params["range"]["start"]["line"];
    let mut found = Vec::new();
    if wants(REFACTOR) {
        found.extend(refactorings(uri, text, &params["range"]));
    }
    for start in find_all(text, PROBLEM, 0) {
        if start["line"] != *line {
            continue;
        }
        let range = json!({ "start": start, "end": end_of_the_word(text, &start) });
        let data = json!({ "uri": uri, "range": range });
        let titles = [FIX, FIX_IN_ANOTHER_FILE, FIX_OUTSIDE, FIX_WITH_A_COMMAND];
        found.extend(titles.map(|title| {
            let action = json!({ "title": title, "kind": QUICK_FIX, "data": data });
            if resolves_later {
                action
            } else {
                resolved(&action)
            }
        }));
        found.push(json!({ "title": "Run", "command": COMMAND }));
    }
    Value::Array(found)
}

pub fn resolved(action: &Value) -> Value {
    let mut action = action.clone();
    let title = action["title"].as_str().unwrap_or_default().to_string();
    if let Some(edit) = edit_of(&title, &action["data"]) {
        action["edit"] = edit;
        return action;
    }
    let data = &action["data"];
    let fix = json!({ "range": data["range"], "newText": FIXED });
    let uri = data["uri"].as_str().unwrap_or_default().to_string();
    let mut changes = json!({ uri.clone(): [fix.clone()] });
    if title == FIX_IN_ANOTHER_FILE {
        changes[format!("{uri}.other")] = json!([fix]);
    } else if title == FIX_OUTSIDE {
        changes[OUTSIDE] = json!([fix]);
    } else if title == FIX_WITH_A_COMMAND {
        action["command"] = json!({ "title": "Run", "command": COMMAND });
    }
    action["edit"] = json!({ "changes": changes });
    action
}

pub fn change_nobody_asked_for(uri: &str) -> Value {
    let start = json!({ "line": 0, "character": 0 });
    let range = json!({ "start": start, "end": start });
    let edit = json!({ "range": range, "newText": "not asked for" });
    json!({ "edit": { "changes": { uri: [edit] } } })
}

fn organize_imports(uri: &str, text: &str) -> Value {
    let is_an_import = |line: &&str| line.starts_with(IMPORT);
    let imports: Vec<&str> = text.lines().take_while(is_an_import).collect();
    let mut sorted = imports.clone();
    sorted.sort_unstable();
    if sorted == imports {
        return json!([]);
    }
    let start = json!({ "line": 0, "character": 0 });
    let end = json!({ "line": imports.len(), "character": 0 });
    let new = format!("{}\n", sorted.join("\n"));
    let edit = json!({ "range": { "start": start, "end": end }, "newText": new });
    json!([{
        "title": "Organize imports",
        "kind": ORGANIZE_IMPORTS,
        "edit": { "changes": { uri: [edit] } },
    }])
}

pub fn without_spaces_at_the_end(text: &str) -> Value {
    if text.contains(CANT_FORMAT) {
        return Value::Null;
    }
    let edits = text.lines().enumerate().filter_map(|(number, line)| {
        let units = |text: &str| text.encode_utf16().count();
        let kept = line.trim_end();
        let start = json!({ "line": number, "character": units(kept) });
        let end = json!({ "line": number, "character": units(line) });
        let has_spaces = kept.len() < line.len();
        has_spaces.then(|| json!({ "range": { "start": start, "end": end }, "newText": "" }))
    });
    edits.collect()
}

pub fn syntax_errors(text: &str) -> Vec<Value> {
    let places = find_all(text, CANT_FORMAT, 0).into_iter();
    let errors = places.map(|start| {
        let range = json!({ "start": start, "end": start });
        json!({
            "range": range,
            "severity": 1,
            "code": SYNTAX_ERROR_CODE,
            "message": "Syntax Error: expected SEMICOLON",
        })
    });
    errors.collect()
}

pub fn names_to_import(text: &str, is_for_rust: bool) -> Vec<Value> {
    let names = text
        .lines()
        .filter_map(|line| line.strip_prefix(NAME_ELSEWHERE));
    let items = names.map(|name| {
        let (details, data) = if is_for_rust {
            let source = format!("(use time::{name})");
            let imports = json!([{ "full_import_path": format!("time::{name}") }]);
            (json!({ "detail": source }), json!({ "imports": imports }))
        } else {
            let import = json!({ "name": name, "moduleSpecifier": "./time" });
            let details = json!({ "description": "./time" });
            (details, json!({ "autoImport": import, "name": name }))
        };
        json!({ "label": name, "labelDetails": details, "data": data })
    });
    items.collect()
}

pub fn import_of(item: &Value) -> Option<Value> {
    let data = &item["data"];
    let line = match data["imports"][0]["full_import_path"].as_str() {
        Some(path) => format!("use {path};\n"),
        None => {
            let name = data["autoImport"]["name"].as_str()?;
            format!("import {{ {name} }} from \"./time\";\n")
        }
    };
    let start = json!({ "line": 0, "character": 0 });
    let range = json!({ "start": start, "end": start });
    Some(json!([{ "range": range, "newText": line }]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_are_sorted_once() {
        let edit = organize_imports("file:///a.ts", "import b\nimport a\nlet c\n");
        let new = &edit[0]["edit"]["changes"]["file:///a.ts"][0]["newText"];
        assert_eq!(new, "import a\nimport b\n");
        assert_eq!(organize_imports("", "import a\nimport b\n"), json!([]));
    }

    #[test]
    fn a_format_takes_spaces_away() {
        let edits = without_spaces_at_the_end("é  \nb\n");
        assert_eq!(edits[0]["range"]["start"]["character"], 1);
        assert_eq!(edits.as_array().map(Vec::len), Some(1));
        assert_eq!(without_spaces_at_the_end(CANT_FORMAT), Value::Null);
        assert_eq!(syntax_errors(CANT_FORMAT).len(), 1);
    }
}
