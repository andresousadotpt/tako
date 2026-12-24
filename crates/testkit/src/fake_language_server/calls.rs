use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::text::{find_all, symbols, word_at};
use super::{FROM_THE_LIBRARY, OUTSIDE_THE_REPO};

const FUNCTION: u32 = 12;
const FILE_AS_A_MODULE: u32 = 2;
const IN_NO_FILE: &str = "bundled:///lib.d.ts";

type Texts = BTreeMap<String, String>;

pub fn function_at(texts: &Texts, uri: &str, position: &Value) -> Value {
    let word = texts.get(uri).map(|text| word_at(text, position));
    let functions = functions(texts).into_iter();
    let found: Vec<Value> = functions
        .filter(|function| function["name"].as_str() == word.as_deref())
        .collect();
    if found.is_empty() {
        Value::Null
    } else {
        Value::Array(found)
    }
}

pub fn callers(texts: &Texts, of: &Value) -> Value {
    let call = format!("{}(", of["name"].as_str().unwrap_or_default());
    let functions = functions(texts);
    let mut found = Vec::new();
    for (uri, text) in texts {
        let mut outside = Vec::new();
        for start in find_all(text, &call, 0) {
            if functions
                .iter()
                .any(|function| is_at(&function["selectionRange"], uri, function, &start))
            {
                continue;
            }
            let around = functions
                .iter()
                .find(|function| is_at(&function["range"], uri, function, &start));
            match around {
                Some(around) => add(&mut found, "from", around, &start),
                None => outside.push(start),
            }
        }
        if let Some(first) = outside.first() {
            add(&mut found, "from", &whole_file(uri), first);
        }
    }
    Value::Array(found)
}

pub fn callees(texts: &Texts, of: &Value) -> Value {
    let uri = of["uri"].as_str().unwrap_or_default();
    let text = texts.get(uri).map(String::as_str).unwrap_or_default();
    let mut found = Vec::new();
    for function in functions(texts).into_iter().chain(library()) {
        let call = format!("{}(", function["name"].as_str().unwrap_or_default());
        for start in find_all(text, &call, 0) {
            let is_the_declaration = is_at(&function["selectionRange"], uri, &function, &start);
            if !is_the_declaration && is_at(&of["range"], uri, of, &start) {
                add(&mut found, "to", &function, &start);
            }
        }
    }
    Value::Array(found)
}

fn add(found: &mut Vec<Value>, side: &str, function: &Value, start: &Value) {
    let range = json!({ "start": start, "end": start });
    let known = found.iter_mut().find(|call| call[side] == *function);
    match known.and_then(|call| call["fromRanges"].as_array_mut()) {
        Some(ranges) => ranges.push(range),
        None => found.push(json!({ side: function, "fromRanges": [range] })),
    }
}

fn functions(texts: &Texts) -> Vec<Value> {
    let mut found = Vec::new();
    for (uri, text) in texts {
        let mut waiting = vec![symbols(text)];
        while let Some(level) = waiting.pop() {
            for symbol in level.as_array().into_iter().flatten() {
                if symbol["kind"] == FUNCTION {
                    let range = &symbol["selectionRange"];
                    let function = item(&symbol["name"], FUNCTION, uri, range);
                    found.push(with_range(function, &symbol["range"]));
                }
                waiting.push(symbol["children"].clone());
            }
        }
    }
    found
}

fn library() -> [Value; 2] {
    let start = json!({ "line": 0, "character": 3 });
    let range = json!({ "start": start, "end": { "line": 0, "character": 15 } });
    let name = json!(FROM_THE_LIBRARY);
    [
        item(
            &name,
            FUNCTION,
            &format!("file://{OUTSIDE_THE_REPO}"),
            &range,
        ),
        item(&name, FUNCTION, IN_NO_FILE, &range),
    ]
}

fn whole_file(uri: &str) -> Value {
    let start = json!({ "line": 0, "character": 0 });
    let name = json!(uri.rsplit('/').next().unwrap_or_default());
    let range = json!({ "start": start, "end": start });
    item(&name, FILE_AS_A_MODULE, uri, &range)
}

fn item(name: &Value, kind: u32, uri: &str, range: &Value) -> Value {
    json!({ "name": name, "kind": kind, "uri": uri, "range": range, "selectionRange": range })
}

fn with_range(mut function: Value, range: &Value) -> Value {
    function["range"] = range.clone();
    function
}

fn is_at(range: &Value, uri: &str, function: &Value, place: &Value) -> bool {
    let place = in_order(place);
    function["uri"] == uri && in_order(&range["start"]) <= place && place < in_order(&range["end"])
}

fn in_order(place: &Value) -> (u64, u64) {
    let number = |field: &str| place[field].as_u64().unwrap_or_default();
    (number("line"), number("character"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(calls: &Value, side: &str) -> Vec<String> {
        let calls = calls.as_array().into_iter().flatten();
        let names = calls.map(|call| call[side]["name"].as_str().unwrap_or_default());
        names.map(str::to_string).collect()
    }

    #[test]
    fn a_function_has_its_callers_and_callees() {
        let texts = Texts::from([
            (
                "file:///a.ts".to_string(),
                "function flush() {\n  push()\n}\nfunction push() {}\n".to_string(),
            ),
            ("file:///b.ts".to_string(), "flush()\n".to_string()),
        ]);
        let at = json!({ "line": 0, "character": 10 });
        let flush = function_at(&texts, "file:///a.ts", &at)[0].clone();
        assert_eq!(names(&callers(&texts, &flush), "from"), ["b.ts"]);
        assert_eq!(names(&callees(&texts, &flush), "to"), ["push"]);
        let at = json!({ "line": 0, "character": 3 });
        assert_eq!(function_at(&texts, "file:///a.ts", &at), Value::Null);
    }
}
