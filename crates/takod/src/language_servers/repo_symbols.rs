use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use lsp_types::{
    Location, OneOf, Position, SymbolInformation, SymbolKind as Kind, WorkspaceSymbol,
    WorkspaceSymbolResponse,
};
use tako_protocol::language_server::{Language, MAX_FOUND_SYMBOLS, RepoSymbol, TextPlace};

use super::answers::{file_path, text_on_disk};
use super::documents::{byte_column, line_of, small};
use super::found_places::Files;
use super::place::Place;
use super::symbols::{has_no_name, shown_name, symbol_kind};

pub struct AnswerOf<F> {
    pub language: Language,
    pub place: Place,
    pub files: F,
    pub symbols: Vec<ServerSymbol>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSymbol {
    name: String,
    kind: Kind,
    path: PathBuf,
    start: Position,
}

struct Found<'a, F> {
    answer: &'a AnswerOf<F>,
    symbol: &'a ServerSymbol,
    name: String,
}

pub fn symbols_in(answer: Option<WorkspaceSymbolResponse>) -> Vec<ServerSymbol> {
    match answer {
        None => Vec::new(),
        Some(WorkspaceSymbolResponse::Flat(symbols)) => {
            symbols.into_iter().filter_map(with_a_place).collect()
        }
        Some(WorkspaceSymbolResponse::Nested(symbols)) => {
            symbols.into_iter().filter_map(with_maybe_a_place).collect()
        }
    }
}

fn with_a_place(symbol: SymbolInformation) -> Option<ServerSymbol> {
    server_symbol(symbol.name, symbol.kind, &symbol.location)
}

fn with_maybe_a_place(symbol: WorkspaceSymbol) -> Option<ServerSymbol> {
    match symbol.location {
        OneOf::Left(location) => server_symbol(symbol.name, symbol.kind, &location),
        OneOf::Right(_) => None,
    }
}

fn server_symbol(name: String, kind: Kind, location: &Location) -> Option<ServerSymbol> {
    Some(ServerSymbol {
        name,
        kind,
        path: file_path(&location.uri)?,
        start: location.range.start,
    })
}

pub fn best_symbols<F: Files>(query: &str, answers: &[AnswerOf<F>]) -> Vec<RepoSymbol> {
    let found = in_their_repos(answers);
    let names: Vec<&str> = found.iter().map(|found| found.name.as_str()).collect();
    let best = tako_search::rank(query, &names, MAX_FOUND_SYMBOLS);
    let mut texts = HashMap::new();
    best.into_iter()
        .map(|best| read_its_line(&found[best.index], &mut texts))
        .collect()
}

fn in_their_repos<F>(answers: &[AnswerOf<F>]) -> Vec<Found<'_, F>> {
    let mut seen = HashSet::new();
    answers
        .iter()
        .flat_map(|answer| answer.symbols.iter().map(move |symbol| (answer, symbol)))
        .filter(|(answer, symbol)| symbol.path.starts_with(&answer.place.real_folder))
        .filter(|(_, symbol)| seen.insert((&symbol.path, symbol.start, &symbol.name)))
        .map(|(answer, symbol)| Found {
            answer,
            symbol,
            name: shown_name(&symbol.name),
        })
        .filter(|found| !found.name.is_empty() && !has_no_name(&found.name))
        .collect()
}

fn read_its_line<'a, F: Files>(
    found: &Found<'a, F>,
    texts: &mut HashMap<&'a PathBuf, Arc<str>>,
) -> RepoSymbol {
    let ServerSymbol {
        name,
        kind,
        path,
        start,
    } = found.symbol;
    let files = &found.answer.files;
    let text = texts
        .entry(path)
        .or_insert_with(|| files.open_text(path).unwrap_or_else(|| text_on_disk(path)));
    let line = line_of(text, start.line);
    let column = column_of_the_name(line, name, start.character);
    RepoSymbol {
        name: found.name.clone(),
        kind: symbol_kind(found.answer.language, *kind, &line[..column]),
        path: files.shown_path(path),
        at: TextPlace {
            line: start.line,
            column: small(column),
        },
    }
}

fn column_of_the_name(line: &str, name: &str, character: u32) -> usize {
    let start = byte_column(line, character);
    start + line[start..].find(name).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::{Value, json};
    use tako_protocol::language_server::SymbolKind;

    use super::*;
    use crate::language_servers::choices::FolderKind;

    struct OnDisk;

    impl Files for OnDisk {
        fn open_text(&self, _: &Path) -> Option<Arc<str>> {
            None
        }

        fn shown_path(&self, path: &Path) -> PathBuf {
            path.to_path_buf()
        }
    }

    struct Open(&'static str);

    impl Files for Open {
        fn open_text(&self, _: &Path) -> Option<Arc<str>> {
            Some(Arc::from(self.0))
        }

        fn shown_path(&self, path: &Path) -> PathBuf {
            Path::new("/linked").join(path.file_name().unwrap())
        }
    }

    fn symbol(name: &str, kind: Kind, path: &Path, line: u32, character: u32) -> Value {
        let at = json!({ "line": line, "character": character });
        json!({
            "name": name,
            "kind": kind,
            "location": {
                "uri": format!("file://{}", path.display()),
                "range": { "start": at, "end": at },
            },
        })
    }

    fn function(name: &str, path: &str) -> Value {
        symbol(name, Kind::FUNCTION, Path::new(path), 0, 0)
    }

    fn answer_in<F>(folder: &Path, files: F, symbols: &[Value]) -> AnswerOf<F> {
        let answer = serde_json::from_value(json!(symbols)).unwrap();
        AnswerOf {
            language: Language::Typescript,
            place: Place {
                folder: folder.to_path_buf(),
                real_folder: folder.to_path_buf(),
                kind: FolderKind::YourFolder,
                repo: None,
                trusted_as: folder.to_path_buf(),
                session_folders: Vec::new(),
            },
            files,
            symbols: symbols_in(Some(answer)),
        }
    }

    fn names(query: &str, answers: &[AnswerOf<OnDisk>]) -> Vec<String> {
        let best = best_symbols(query, answers).into_iter();
        best.map(|symbol| symbol.name).collect()
    }

    #[test]
    fn the_name_you_typed_goes_first_then_names_that_start_with_it() {
        let api = [
            function("withRetry", "/api/a.ts"),
            function("retryAfter", "/api/a.ts"),
            function("sleep", "/api/a.ts"),
        ];
        let web = [function("retry", "/web/a.ts")];
        let answers = [
            answer_in(Path::new("/api"), OnDisk, &api),
            answer_in(Path::new("/web"), OnDisk, &web),
        ];
        assert_eq!(
            names("retry", &answers),
            ["retry", "retryAfter", "withRetry"]
        );
    }

    #[test]
    fn a_name_outside_the_repo_or_with_no_place_is_left_out() {
        let library =
            json!({ "name": "retry", "kind": 12, "location": { "uri": "file:///api/b.ts" } });
        let symbols = [
            function("retry", "/lib/a.ts"),
            function("retry() callback", "/api/a.ts"),
            function(" ", "/api/a.ts"),
        ];
        let outside = answer_in(Path::new("/api"), OnDisk, &symbols);
        let no_range = answer_in(Path::new("/api"), OnDisk, &[library]);
        assert_eq!(names("retry", &[outside, no_range]), Vec::<String>::new());
        assert_eq!(symbols_in(None), Vec::new());
    }

    #[test]
    fn a_name_that_two_servers_know_shows_once() {
        let inside = [function("retry", "/api/web/a.ts")];
        let answers = [Path::new("/api"), Path::new("/api/web")]
            .map(|folder| answer_in(folder, OnDisk, &inside));
        assert_eq!(names("retry", &answers), ["retry"]);
    }

    #[test]
    fn at_most_50_come_back_and_the_exact_name_is_one_of_them() {
        let mut symbols: Vec<Value> = (0..200)
            .map(|index| function(&format!("aRetry{index}"), "/api/a.ts"))
            .collect();
        symbols.push(function("retry", "/api/z.ts"));
        let names = names("retry", &[answer_in(Path::new("/api"), OnDisk, &symbols)]);
        assert_eq!(names.len(), MAX_FOUND_SYMBOLS);
        assert_eq!(names[0], "retry");
    }

    #[test]
    fn a_place_is_the_name_in_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.ts");
        fs::write(&file, "\n/* 🐙 */ export function retry() {}\n").unwrap();
        let of_the_declaration = symbol("retry", Kind::FUNCTION, &file, 1, 9);
        let answers = [answer_in(folder.path(), OnDisk, &[of_the_declaration])];
        let found = best_symbols("retry", &answers);
        let column = "/* 🐙 */ export function ".len();
        assert_eq!((found[0].at.line, found[0].at.column), (1, small(column)));
    }

    #[test]
    fn an_open_text_goes_before_the_disk_and_keeps_your_path() {
        let batch = symbol("Batch", Kind::CLASS, Path::new("/api/a.ts"), 0, 14);
        let files = Open("  export type Batch = {}");
        let found = best_symbols("batch", &[answer_in(Path::new("/api"), files, &[batch])]);
        assert_eq!(found[0].kind, SymbolKind::Type);
        assert_eq!(found[0].path, Path::new("/linked/a.ts"));
        assert_eq!(found[0].at.column, 14);
    }

    #[test]
    fn a_file_that_is_gone_opens_at_the_start_of_the_line() {
        let gone = symbol("retry", Kind::FUNCTION, Path::new("/api/gone.ts"), 4, 9);
        let found = best_symbols("retry", &[answer_in(Path::new("/api"), OnDisk, &[gone])]);
        assert_eq!((found[0].at.line, found[0].at.column), (4, 0));
    }
}
