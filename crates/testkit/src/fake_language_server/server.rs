use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::calls;
use super::colors;
use super::edits;
use super::hints;
use super::renames::{self, Asked};
use super::text::{self, apply, find, word_at};
use super::{
    Behavior, CHANGES_THE_COLORS, CHANGES_THE_HINTS, CRASHES_ON_HOVER, CRASHES_WHEN_OPEN, Files,
    HAS_NO_DEFINITION, INCOMPLETE, LAST_WORDS, NEVER_ANSWERS, OUTSIDE_THE_REPO, PROBLEM,
    PROBLEM_CODE, REFUSES_COLORS, REFUSES_HINTS, framing,
};

const CONFIGURATION: u64 = 1;
const WATCH: u64 = 2;
const CHANGE_NOBODY_ASKED_FOR: u64 = 3;
const HINTS_CHANGED: u64 = 4;
const COLORS_CHANGED: u64 = 5;
const TEXT_REQUESTS: &str = "textDocument/";

struct Server<'a, O> {
    behavior: &'a Behavior,
    output: O,
    texts: BTreeMap<String, String>,
    capabilities: Value,
}

pub fn serve(
    files: &Files,
    behavior: &Behavior,
    mut input: impl BufRead,
    output: impl Write,
) -> io::Result<()> {
    let mut server = Server {
        behavior,
        output,
        texts: BTreeMap::new(),
        capabilities: Value::Null,
    };
    while let Some(message) = framing::read(&mut input)? {
        let method = message["method"].as_str().unwrap_or("response").to_string();
        let params = match message.get("params") {
            Some(params) => params.clone(),
            None => message.get("error").unwrap_or(&message["result"]).clone(),
        };
        files.note(&method, &params)?;
        if method == "exit" {
            return Ok(());
        }
        match message.get("id") {
            Some(id) if method != "response" => server.answer(&method, &params, id)?,
            _ => server.note(&method, &params)?,
        }
    }
    Ok(())
}

impl<O: Write> Server<'_, O> {
    fn answer(&mut self, method: &str, params: &Value, id: &Value) -> io::Result<()> {
        let result = match method {
            "initialize" => {
                self.capabilities = params["capabilities"].clone();
                json!({ "capabilities": {
                    "aNewerCapability": { "deep": true },
                    "semanticTokensProvider": colors::provider(),
                } })
            }
            method if method.starts_with(TEXT_REQUESTS) && has_null(params) => {
                return self.refuse(id, "null isn't allowed");
            }
            "textDocument/prepareRename" => {
                match renames::can_rename(self.text(params), &params["position"]) {
                    Ok(range) => range,
                    Err(reason) => return self.refuse(id, reason),
                }
            }
            "textDocument/rename" => {
                let asked = Asked {
                    uri: params["textDocument"]["uri"].as_str().unwrap_or_default(),
                    position: &params["position"],
                    new: params["newName"].as_str().unwrap_or_default(),
                    is_for_rust: self.is_for_rust(),
                };
                renames::rename(&self.texts_in_the_repo()?, &asked)?
            }
            "textDocument/definition" if self.word(params) == HAS_NO_DEFINITION => Value::Null,
            "textDocument/definition"
            | "textDocument/declaration"
            | "textDocument/typeDefinition" => self.definition(params)?,
            "textDocument/implementation" => self.implementations(params),
            "textDocument/references" => {
                if self.word(params) == NEVER_ANSWERS {
                    return Ok(());
                }
                self.uses(params)
            }
            "textDocument/documentHighlight" => {
                if self.word(params) == NEVER_ANSWERS {
                    return Ok(());
                }
                self.same_symbol(params)
            }
            "textDocument/documentSymbol" => text::symbols(self.text(params)),
            "workspace/symbol" => {
                if self.behavior.ignores_symbol_searches || params["query"] == NEVER_ANSWERS {
                    return Ok(());
                }
                self.symbols_in_the_repo()?
            }
            "textDocument/prepareCallHierarchy" => {
                if self.word(params) == NEVER_ANSWERS {
                    return Ok(());
                }
                let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();
                calls::function_at(&self.texts_in_the_repo()?, uri, &params["position"])
            }
            "callHierarchy/incomingCalls" => {
                calls::callers(&self.texts_in_the_repo()?, &params["item"])
            }
            "callHierarchy/outgoingCalls" => {
                calls::callees(&self.texts_in_the_repo()?, &params["item"])
            }
            "textDocument/semanticTokens/range" => {
                if self.text(params).contains(NEVER_ANSWERS) {
                    return Ok(());
                }
                if self.text(params).contains(REFUSES_COLORS) {
                    return self.refuse(id, "content modified");
                }
                colors::colors(self.text(params), &params["range"])
            }
            "textDocument/inlayHint" => {
                if self.text(params).contains(NEVER_ANSWERS) {
                    return Ok(());
                }
                if self.text(params).contains(REFUSES_HINTS) {
                    return self.refuse(id, "content modified");
                }
                hints::hints(self.text(params))
            }
            "textDocument/completion" => {
                if self.word(params) == NEVER_ANSWERS {
                    return Ok(());
                }
                let mut items = text::names(self.text(params));
                items.extend(edits::names_to_import(
                    self.text(params),
                    self.is_for_rust(),
                ));
                json!({
                    "isIncomplete": self.word(params).starts_with(INCOMPLETE),
                    "items": items,
                })
            }
            "completionItem/resolve" => resolved(params),
            "textDocument/codeAction" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();
                let change = edits::change_nobody_asked_for(uri);
                self.request(CHANGE_NOBODY_ASKED_FOR, "workspace/applyEdit", &change)?;
                edits::actions(uri, self.text(params), params, self.is_for_rust())
            }
            "codeAction/resolve" => edits::resolved(params),
            "textDocument/formatting" => {
                if self.text(params).contains(NEVER_ANSWERS) {
                    return Ok(());
                }
                edits::without_spaces_at_the_end(self.text(params))
            }
            "textDocument/signatureHelp" => text::signature(self.text(params), &params["position"]),
            "textDocument/hover" => {
                let word = self.word(params);
                if word == CRASHES_ON_HOVER {
                    crash();
                }
                if word == NEVER_ANSWERS {
                    return Ok(());
                }
                json!({ "contents": { "kind": "markdown", "value": format!("hover {word}") } })
            }
            "textDocument/diagnostic" => {
                let mut problems = problems_in(self.text(params));
                problems.extend(edits::syntax_errors(self.text(params)));
                json!({ "kind": "full", "items": problems })
            }
            _ => Value::Null,
        };
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn refuse(&mut self, id: &Value, reason: &str) -> io::Result<()> {
        let error = json!({ "code": -32602, "message": reason });
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "error": error }))
    }

    fn note(&mut self, method: &str, params: &Value) -> io::Result<()> {
        let document = &params["textDocument"];
        let uri = document["uri"].as_str().unwrap_or_default().to_string();
        match method {
            "initialized" => return self.initialized(),
            "textDocument/didOpen" => {
                let text = document["text"].as_str().unwrap_or_default();
                self.texts.insert(uri.clone(), text.to_string());
            }
            "textDocument/didChange" => {
                let text = self.texts.entry(uri.clone()).or_default();
                for change in params["contentChanges"].as_array().into_iter().flatten() {
                    apply(text, change);
                }
            }
            "textDocument/didClose" => {
                self.texts.remove(&uri);
                return Ok(());
            }
            "textDocument/didSave" => return self.check_the_closed_files(),
            _ => return Ok(()),
        }
        if self.texts[&uri].contains(CHANGES_THE_HINTS) {
            self.request(HINTS_CHANGED, "workspace/inlayHint/refresh", &Value::Null)?;
        }
        if self.texts[&uri].contains(CHANGES_THE_COLORS) {
            let refresh = "workspace/semanticTokens/refresh";
            self.request(COLORS_CHANGED, refresh, &Value::Null)?;
        }
        self.publish_problems(&uri, &document["version"])
    }

    fn initialized(&mut self) -> io::Result<()> {
        let workspace = &self.capabilities["workspace"];
        let takes_files = workspace["didChangeWatchedFiles"]["dynamicRegistration"] == true;
        let takes_settings = workspace["configuration"] == true;
        if takes_settings {
            let items = json!({ "items": [{ "section": "js/ts" }, { "section": "editor" }] });
            self.request(CONFIGURATION, "workspace/configuration", &items)?;
        }
        if takes_files {
            let watchers = json!({ "watchers": [{ "globPattern": "**/*.ts" }] });
            let registration = json!({ "registrations": [{
                "id": "files",
                "method": "workspace/didChangeWatchedFiles",
                "registerOptions": watchers,
            }] });
            self.request(WATCH, "client/registerCapability", &registration)?;
        }
        self.notify("an/unknownNotification", &json!({}))?;
        if self.is_for_rust() {
            self.report_status(false)?;
            thread::sleep(Duration::from_millis(self.behavior.reads_the_repo_for_ms));
            self.report_status(true)?;
        }
        Ok(())
    }

    fn report_status(&mut self, quiescent: bool) -> io::Result<()> {
        let status = json!({ "health": "ok", "quiescent": quiescent });
        self.notify("experimental/serverStatus", &status)
    }

    fn publish_problems(&mut self, uri: &str, version: &Value) -> io::Result<()> {
        let text = &self.texts[uri];
        if text.contains(CRASHES_WHEN_OPEN) {
            crash();
        }
        if !uri.ends_with(".rs") {
            return Ok(());
        }
        let problems = problems_in(text);
        let published = json!({ "uri": uri, "version": version, "diagnostics": problems });
        self.notify("textDocument/publishDiagnostics", &published)
    }

    fn check_the_closed_files(&mut self) -> io::Result<()> {
        self.publish_for_a_closed_file(Path::new(OUTSIDE_THE_REPO), PROBLEM)?;
        for path in sources()? {
            let text = fs::read_to_string(&path)?;
            self.publish_for_a_closed_file(&path, &text)?;
        }
        Ok(())
    }

    fn texts_in_the_repo(&self) -> io::Result<BTreeMap<String, String>> {
        let mut texts = self.texts.clone();
        for path in sources()?
            .iter()
            .filter(|path| self.speaks_its_language(path))
        {
            let text = fs::read_to_string(path)?;
            texts.entry(uri_of(path)).or_insert(text);
        }
        Ok(texts)
    }

    fn symbols_in_the_repo(&self) -> io::Result<Value> {
        let texts = self.texts_in_the_repo()?;
        let found = texts
            .iter()
            .flat_map(|(uri, text)| text::places_of_names(uri, text));
        Ok(found.collect())
    }

    fn speaks_its_language(&self, path: &Path) -> bool {
        path.extension().is_some_and(|ending| ending == "rs") == self.is_for_rust()
    }

    fn is_for_rust(&self) -> bool {
        self.capabilities["experimental"]["serverStatusNotification"] == true
    }

    fn publish_for_a_closed_file(&mut self, path: &Path, text: &str) -> io::Result<()> {
        let uri = uri_of(path);
        if self.texts.contains_key(&uri) {
            return Ok(());
        }
        let published = json!({ "uri": uri, "diagnostics": problems_in(text) });
        self.notify("textDocument/publishDiagnostics", &published)
    }

    fn definition(&self, params: &Value) -> io::Result<Value> {
        let word = self.word(params);
        let find = |texts: &BTreeMap<String, String>| -> Vec<Value> {
            let found = texts.iter().filter_map(|(uri, text)| {
                let range = text::definition(text, &word)?;
                Some(json!({ "uri": uri, "range": range }))
            });
            found.collect()
        };
        let found = find(&self.texts);
        Ok(Value::Array(if found.is_empty() {
            find(&self.texts_in_the_repo()?)
        } else {
            found
        }))
    }

    fn implementations(&self, params: &Value) -> Value {
        let implements = format!("impl {} for", self.word(params));
        self.every(&implements, "impl ".len(), |_, _| true)
    }

    fn uses(&self, params: &Value) -> Value {
        let word = self.word(params);
        let includes_declarations = params["context"]["includeDeclaration"] == true;
        self.every(&word, 0, |text, start| {
            includes_declarations || !text::declares(text, &word, start)
        })
    }

    fn same_symbol(&self, params: &Value) -> Value {
        let word = self.word(params);
        let found = text::find_all(self.text(params), &word, 0).into_iter();
        let ranges = found.map(|start| {
            let end = text::end_of_the_word(self.text(params), &start);
            json!({ "range": { "start": start, "end": end } })
        });
        ranges.collect()
    }

    fn every(&self, wanted: &str, skip: usize, is_one: impl Fn(&str, &Value) -> bool) -> Value {
        let mut found = Vec::new();
        for (uri, text) in &self.texts {
            for start in text::find_all(text, wanted, skip) {
                if is_one(text, &start) {
                    let end = text::end_of_the_word(text, &start);
                    let range = json!({ "start": start, "end": end });
                    found.push(json!({ "uri": uri, "range": range }));
                }
            }
        }
        Value::Array(found)
    }

    fn text(&self, params: &Value) -> &str {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();
        self.texts.get(uri).map(String::as_str).unwrap_or_default()
    }

    fn word(&self, params: &Value) -> String {
        word_at(self.text(params), &params["position"])
    }

    fn request(&mut self, id: u64, method: &str, params: &Value) -> io::Result<()> {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
    }

    fn notify(&mut self, method: &str, params: &Value) -> io::Result<()> {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn send(&mut self, message: &Value) -> io::Result<()> {
        framing::write(&mut self.output, message)
    }
}

fn sources() -> io::Result<Vec<PathBuf>> {
    let folder = std::env::current_dir()?.canonicalize()?.join("src");
    if !folder.exists() {
        return Ok(Vec::new());
    }
    fs::read_dir(folder)?.map(|file| Ok(file?.path())).collect()
}

fn uri_of(path: &Path) -> String {
    format!("file://{}", path.display())
}

fn resolved(item: &Value) -> Value {
    let name = item["data"]["name"].as_str().unwrap_or_default();
    let mut item = item.clone();
    if let Some(import) = edits::import_of(&item) {
        item["additionalTextEdits"] = import;
        return item;
    }
    item["detail"] = json!(format!("function {name}(ms: number): void"));
    item["documentation"] = json!(format!("Docs of {name}."));
    item
}

fn has_null(params: &Value) -> bool {
    match params {
        Value::Null => true,
        Value::Array(items) => items.iter().any(has_null),
        Value::Object(fields) => fields.values().any(has_null),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

fn problems_in(text: &str) -> Vec<Value> {
    find(text, PROBLEM, 0)
        .map(|start| {
            let end = json!({
                "line": start["line"],
                "character": start["character"].as_u64().unwrap_or_default() + 9,
            });
            let range = json!({ "start": start, "end": end });
            json!({ "range": range, "severity": 1, "code": PROBLEM_CODE, "message": "This is a problem." })
        })
        .into_iter()
        .collect()
}

fn crash() -> ! {
    eprintln!("thread 'main' panicked\n{LAST_WORDS}\n");
    std::process::exit(101);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_a_definition_from_the_text_it_was_sent() {
        let folder = tempfile::tempdir().unwrap();
        let files = Files {
            folder: folder.path().to_path_buf(),
        };
        let mut input = Vec::new();
        let position = json!({ "line": 1, "character": 1 });
        for message in [
            json!({ "id": 1, "method": "initialize", "params": { "capabilities": {} } }),
            json!({ "method": "textDocument/didOpen", "params": { "textDocument": {
                "uri": "file:///a.rs", "version": 1, "text": "fn run() {}\nrun()\n",
            } } }),
            json!({ "id": 2, "method": "textDocument/definition", "params": {
                "textDocument": { "uri": "file:///a.rs" }, "position": position,
            } }),
            json!({ "method": "exit" }),
        ] {
            framing::write(&mut input, &message).unwrap();
        }
        let mut output = Vec::new();
        serve(&files, &Behavior::default(), input.as_slice(), &mut output).unwrap();
        let mut output = output.as_slice();
        let mut last = Value::Null;
        while let Some(message) = framing::read(&mut output).unwrap() {
            last = message;
        }
        assert_eq!(last["result"][0]["range"]["start"]["character"], 3);
    }
}
