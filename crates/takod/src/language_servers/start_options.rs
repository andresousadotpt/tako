use std::path::{Path, PathBuf};

use lsp_types::{CodeActionKind, Url};
use serde_json::{Value, json};
use tako_protocol::language_server::Language;

const MOST_FOUND_NAMES: u32 = 10_000;

pub fn initialize_params(
    language: Language,
    folder: &Path,
    repo_code: bool,
    settings: &Value,
) -> Option<Value> {
    let folder_url = Url::from_directory_path(folder).ok()?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    Some(json!({
        "processId": std::process::id(),
        "clientInfo": { "name": "tako", "version": tako_protocol::VERSION },
        "rootUri": folder_url,
        "workspaceFolders": [{ "uri": folder_url, "name": name }],
        "initializationOptions": settings,
        "capabilities": capabilities(language, repo_code),
    }))
}

pub fn settings(language: Language, repo_code: bool, linked_projects: &[PathBuf]) -> Value {
    let mut settings = own_settings(language, repo_code);
    if !linked_projects.is_empty() {
        settings["linkedProjects"] = json!(linked_projects);
    }
    settings
}

fn own_settings(language: Language, repo_code: bool) -> Value {
    match language {
        Language::Rust => json!({
            "cargo": {
                "buildScripts": { "enable": repo_code },
                "targetDir": repo_code,
            },
            "procMacro": { "enable": repo_code },
            "checkOnSave": repo_code,
            "cachePriming": { "enable": false },
            "workspace": {
                "symbol": { "search": { "kind": "all_symbols", "limit": MOST_FOUND_NAMES } },
            },
        }),
        Language::Typescript => json!({ "runExternalCode": repo_code }),
    }
}

pub fn checks_the_whole_repo(language: Language, repo_code: bool) -> bool {
    language == Language::Rust && repo_code
}

pub fn takes_saves(language: Language, repo_code: bool) -> bool {
    checks_the_whole_repo(language, repo_code)
}

pub fn sends_docs_only_when_asked(language: Language) -> bool {
    language == Language::Typescript
}

pub fn fixes_only_problems_it_gets(language: Language) -> bool {
    language == Language::Typescript
}

pub fn kinds_in_the_menu(language: Language) -> Vec<CodeActionKind> {
    match language {
        Language::Rust => vec![CodeActionKind::QUICKFIX, CodeActionKind::REFACTOR],
        Language::Typescript => vec![CodeActionKind::QUICKFIX],
    }
}

pub fn renames_every_use_only_from_the_definition(language: Language) -> bool {
    language == Language::Typescript
}

pub fn sends_problems_only_when_asked(language: Language) -> bool {
    language == Language::Typescript
}

fn color_options() -> Value {
    json!({
        "dynamicRegistration": false,
        "requests": { "range": true },
        "tokenTypes": [
            "class", "enum", "enumMember", "function", "interface", "macro", "method",
            "namespace", "parameter", "property", "struct", "type", "typeParameter", "variable",
        ],
        "tokenModifiers": ["defaultLibrary", "readonly"],
        "formats": ["relative"],
        "augmentsSyntaxTokens": true,
    })
}

fn capabilities(language: Language, repo_code: bool) -> Value {
    let is_typescript = language == Language::Typescript;
    let asks_for_problems = sends_problems_only_when_asked(language);
    json!({
        "general": { "positionEncodings": ["utf-16"] },
        "workspace": {
            "configuration": is_typescript,
            "workspaceFolders": true,
            "inlayHint": { "refreshSupport": true },
            "semanticTokens": { "refreshSupport": true },
            "workspaceEdit": {
                "documentChanges": true,
                "resourceOperations": ["create", "rename"],
            },
            "didChangeWatchedFiles": {
                "dynamicRegistration": is_typescript,
                "relativePatternSupport": is_typescript,
            },
        },
        "textDocument": {
            "synchronization": { "didSave": takes_saves(language, repo_code) },
            "definition": { "linkSupport": false },
            "callHierarchy": { "dynamicRegistration": false },
            "inlayHint": { "dynamicRegistration": false },
            "semanticTokens": color_options(),
            "documentSymbol": { "hierarchicalDocumentSymbolSupport": true },
            "completion": {
                "contextSupport": true,
                "completionItem": {
                    "snippetSupport": false,
                    "labelDetailsSupport": true,
                    "documentationFormat": ["markdown", "plaintext"],
                    "resolveSupport": { "properties": ["additionalTextEdits"] },
                },
            },
            "codeAction": {
                "codeActionLiteralSupport": {
                    "codeActionKind": {
                        "valueSet": ["quickfix", "refactor", "source.organizeImports"],
                    },
                },
                "dataSupport": true,
                "disabledSupport": true,
                "resolveSupport": { "properties": ["edit"] },
            },
            "rename": { "prepareSupport": true },
            "formatting": { "dynamicRegistration": false },
            "signatureHelp": {
                "signatureInformation": {
                    "documentationFormat": ["markdown", "plaintext"],
                    "parameterInformation": { "labelOffsetSupport": true },
                    "activeParameterSupport": true,
                },
            },
            "hover": { "contentFormat": ["markdown", "plaintext"] },
            "publishDiagnostics": { "versionSupport": true },
            "diagnostic": asks_for_problems.then(|| json!({ "dynamicRegistration": false })),
        },
        "experimental": { "serverStatusNotification": !is_typescript },
    })
}

pub fn configuration(section: Option<&str>) -> Value {
    match section {
        Some("js/ts") => json!({
            "tsserver": { "automaticTypeAcquisition": { "enabled": false } },
            "suggest": { "autoImports": true },
            "inlayHints": {
                "parameterNames": {
                    "enabled": "all",
                    "suppressWhenArgumentMatchesName": false,
                },
                "parameterTypes": { "enabled": true },
                "variableTypes": {
                    "enabled": true,
                    "suppressWhenTypeMatchesName": false,
                },
                "propertyDeclarationTypes": { "enabled": true },
                "functionLikeReturnTypes": { "enabled": true },
            },
        }),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(language: Language, repo_code: bool) -> Value {
        let settings = settings(language, repo_code, &[]);
        initialize_params(language, Path::new("/repos/api"), repo_code, &settings).unwrap()
    }

    fn options(language: Language, repo_code: bool) -> Value {
        params(language, repo_code)["initializationOptions"].clone()
    }

    #[test]
    fn rust_analyzer_finds_the_projects_until_a_file_has_none() {
        let linked =
            |files: &[PathBuf]| settings(Language::Rust, false, files)["linkedProjects"].clone();
        assert_eq!(linked(&[]), Value::Null);
        let file = PathBuf::from("/repos/course/a.rs");
        assert_eq!(linked(&[file]), json!(["/repos/course/a.rs"]));
    }

    #[test]
    fn rust_analyzer_runs_the_repos_code_only_when_you_allowed_it() {
        for repo_code in [false, true] {
            let options = options(Language::Rust, repo_code);
            assert_eq!(options["cargo"]["buildScripts"]["enable"], repo_code);
            assert_eq!(options["cargo"]["targetDir"], repo_code);
            assert_eq!(options["procMacro"]["enable"], repo_code);
            assert_eq!(options["checkOnSave"], repo_code);
            assert_eq!(options["cachePriming"]["enable"], false);
            assert_eq!(takes_saves(Language::Rust, repo_code), repo_code);
        }
    }

    #[test]
    fn rust_analyzer_finds_every_name_in_the_repo() {
        let search = options(Language::Rust, false)["workspace"]["symbol"]["search"].clone();
        assert_eq!(search["kind"], "all_symbols");
        assert_eq!(search["limit"], MOST_FOUND_NAMES);
    }

    #[test]
    fn tsc_runs_the_repos_code_only_when_you_allowed_it() {
        for repo_code in [false, true] {
            let options = options(Language::Typescript, repo_code);
            assert_eq!(options["runExternalCode"], repo_code);
            assert!(!takes_saves(Language::Typescript, repo_code));
        }
    }

    #[test]
    fn tsc_never_fetches_types() {
        let settings = configuration(Some("js/ts"));
        assert_eq!(
            settings["tsserver"]["automaticTypeAcquisition"]["enabled"],
            false
        );
        assert_eq!(configuration(Some("editor")), Value::Null);
        assert_eq!(configuration(None), Value::Null);
    }

    #[test]
    fn tsc_shows_every_type_and_parameter_name_that_the_code_leaves_out() {
        let shown = configuration(Some("js/ts"))["inlayHints"].clone();
        assert_eq!(shown["parameterNames"]["enabled"], "all");
        let names = &shown["parameterNames"];
        assert_eq!(names["suppressWhenArgumentMatchesName"], false);
        let types = &shown["variableTypes"];
        assert_eq!(types["suppressWhenTypeMatchesName"], false);
        for kind in [
            "parameterTypes",
            "variableTypes",
            "propertyDeclarationTypes",
            "functionLikeReturnTypes",
        ] {
            assert_eq!(shown[kind]["enabled"], true, "{kind}");
        }
    }

    #[test]
    fn both_servers_say_when_their_hints_and_colors_change() {
        for language in [Language::Rust, Language::Typescript] {
            let params = params(language, false);
            let hints = &params["capabilities"]["workspace"]["inlayHint"];
            assert_eq!(hints["refreshSupport"], true);
            let colors = &params["capabilities"]["workspace"]["semanticTokens"];
            assert_eq!(colors["refreshSupport"], true);
        }
    }

    #[test]
    fn completion_has_names_to_import_and_no_snippets() {
        for language in [Language::Rust, Language::Typescript] {
            let params = params(language, true);
            let item = &params["capabilities"]["textDocument"]["completion"]["completionItem"];
            assert_eq!(item["snippetSupport"], false);
            let with_an_import = json!({ "properties": ["additionalTextEdits"] });
            assert_eq!(item["resolveSupport"], with_an_import);
        }
        let settings = configuration(Some("js/ts"));
        assert_eq!(settings["suggest"]["autoImports"], true);
    }

    #[test]
    fn takod_takes_edits_and_no_commands() {
        for language in [Language::Rust, Language::Typescript] {
            let params = params(language, true);
            let workspace = &params["capabilities"]["workspace"];
            assert_eq!(workspace["applyEdit"], Value::Null);
            assert_eq!(workspace["executeCommand"], Value::Null);
            let operations = &workspace["workspaceEdit"]["resourceOperations"];
            assert_eq!(*operations, json!(["create", "rename"]));
            let fixes = &params["capabilities"]["textDocument"]["codeAction"];
            assert_eq!(fixes["resolveSupport"]["properties"], json!(["edit"]));
        }
    }

    #[test]
    fn rust_analyzer_sends_its_own_problems() {
        let asks = |language| {
            let params = params(language, false);
            !params["capabilities"]["textDocument"]["diagnostic"].is_null()
        };
        for language in [Language::Rust, Language::Typescript] {
            assert_eq!(asks(language), sends_problems_only_when_asked(language));
        }
        assert!(!asks(Language::Rust));
    }

    #[test]
    fn only_tsc_gets_file_changes_from_tako() {
        let offers = |language| {
            let params = params(language, true);
            params["capabilities"]["workspace"]["didChangeWatchedFiles"]["dynamicRegistration"]
                .clone()
        };
        assert_eq!(offers(Language::Typescript), true);
        assert_eq!(offers(Language::Rust), false);
    }
}
