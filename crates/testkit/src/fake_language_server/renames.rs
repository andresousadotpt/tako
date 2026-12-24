use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::text::{declares, end_of_the_word, find_all, word_at};
use super::{
    CHANGES_A_FILE_EVERY_TIME, CHANGES_A_FILE_ONCE, FROM_THE_LIBRARY, IN_FILES_OUTSIDE,
    READ_FROM_AN_OLD_TEXT,
};

const LIBRARY: &str =
    "You cannot rename elements that are defined in the standard TypeScript library.";
const OUTSIDE: [&str; 2] = [
    "file:///elsewhere/src/lib.rs",
    "file:///elsewhere/src/main.rs",
];
const FILE: &str = "file://";

pub struct Asked<'a> {
    pub uri: &'a str,
    pub position: &'a Value,
    pub new: &'a str,
    pub is_for_rust: bool,
}

pub fn can_rename(text: &str, position: &Value) -> Result<Value, &'static str> {
    let word = word_at(text, position);
    if word == FROM_THE_LIBRARY {
        return Err(LIBRARY);
    }
    if word.is_empty() {
        return Err("No references found at position");
    }
    let range = every(text, &word)
        .into_iter()
        .find(|range| contains(range, position));
    Ok(range.unwrap_or_default())
}

pub fn rename(texts: &BTreeMap<String, String>, asked: &Asked<'_>) -> io::Result<Value> {
    let text = texts.get(asked.uri).map(String::as_str).unwrap_or_default();
    let word = word_at(text, asked.position);
    let is_at_the_definition = every(text, &word)
        .iter()
        .any(|range| contains(range, asked.position) && is_defined_at(text, &word, range));
    if !asked.is_for_rust && !is_at_the_definition {
        return Ok(json!({ "changes": { asked.uri: only_here(text, &word, asked.new) } }));
    }
    let mut changes = Vec::new();
    let mut moves = Vec::new();
    for (uri, text) in texts {
        let shift = u64::from(word == READ_FROM_AN_OLD_TEXT);
        let edits: Vec<Value> = every(text, &word)
            .into_iter()
            .map(|range| json!({ "range": moved(range, shift), "newText": asked.new }))
            .collect();
        if !edits.is_empty() {
            changes.push(edits_of(uri, &edits));
        }
        if uri.ends_with(&format!("/{word}.rs")) {
            let new = uri.replace(&format!("/{word}.rs"), &format!("/{}.rs", asked.new));
            moves.push(json!({ "kind": "rename", "oldUri": uri, "newUri": new }));
        }
    }
    if word == IN_FILES_OUTSIDE {
        let start = json!({ "line": 0, "character": 0 });
        let edit = json!({ "range": { "start": start, "end": start }, "newText": asked.new });
        changes.extend(OUTSIDE.map(|uri| edits_of(uri, std::slice::from_ref(&edit))));
    }
    change_a_file(texts, &word, asked.uri)?;
    changes.extend(moves);
    Ok(json!({ "documentChanges": changes }))
}

fn change_a_file(texts: &BTreeMap<String, String>, word: &str, asked: &str) -> io::Result<()> {
    let every_time = word == CHANGES_A_FILE_EVERY_TIME;
    if !every_time && word != CHANGES_A_FILE_ONCE {
        return Ok(());
    }
    let others = texts.iter().filter(|(uri, _)| *uri != asked);
    for (uri, text) in others {
        let path = PathBuf::from(uri.trim_start_matches(FILE));
        if text.contains(word) && (every_time || !text.ends_with("\n\n")) {
            fs::write(path, format!("{text}\n"))?;
        }
    }
    Ok(())
}

fn every(text: &str, word: &str) -> Vec<Value> {
    let starts = find_all(text, word, 0).into_iter();
    starts
        .filter(|start| word_at(text, start) == word)
        .map(|start| json!({ "start": start, "end": end_of_the_word(text, &start) }))
        .collect()
}

fn only_here(text: &str, word: &str, new: &str) -> Value {
    let edits = every(text, word).into_iter().map(|range| {
        let is_the_import = declares(text, word, &range["start"]);
        let new = if is_the_import {
            format!("{word} as {new}")
        } else {
            new.to_string()
        };
        json!({ "range": range, "newText": new })
    });
    edits.collect()
}

fn is_defined_at(text: &str, word: &str, range: &Value) -> bool {
    super::text::definition(text, word).is_some_and(|definition| definition == *range)
}

fn contains(range: &Value, position: &Value) -> bool {
    let column = |place: &Value| place["character"].as_u64();
    range["start"]["line"] == position["line"]
        && column(&range["start"]) <= column(position)
        && column(position) <= column(&range["end"])
}

fn moved(mut range: Value, by: u64) -> Value {
    for end in ["start", "end"] {
        let column = range[end]["character"].as_u64().unwrap_or_default();
        range[end]["character"] = json!(column + by);
    }
    range
}

fn edits_of(uri: &str, edits: &[Value]) -> Value {
    json!({ "textDocument": { "uri": uri, "version": null }, "edits": edits })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(uri: &str, position: &Value, is_for_rust: bool) -> Value {
        let texts = [
            ("file:///src/time.ts", "function sleep() {}\n"),
            ("file:///src/net.ts", "import { sleep }\nsleep()\n"),
        ];
        let texts = texts.map(|(uri, text)| (uri.to_string(), text.to_string()));
        let asked = Asked {
            uri,
            position,
            new: "pause",
            is_for_rust,
        };
        rename(&BTreeMap::from(texts), &asked).unwrap()
    }

    #[test]
    fn a_use_in_typescript_only_gets_another_name_for_the_import() {
        let position = json!({ "line": 1, "character": 1 });
        let found = asked("file:///src/net.ts", &position, false);
        let edits = &found["changes"]["file:///src/net.ts"];
        assert_eq!(edits[0]["newText"], "sleep as pause");
        assert_eq!(edits[1]["newText"], "pause");
    }

    #[test]
    fn a_definition_renames_every_file() {
        let position = json!({ "line": 0, "character": 9 });
        let found = asked("file:///src/time.ts", &position, false);
        assert_eq!(found["documentChanges"].as_array().map(Vec::len), Some(2));
    }
}
