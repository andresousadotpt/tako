use std::ops::ControlFlow;
use std::sync::OnceLock;

use tree_sitter::{
    ParseOptions, Parser, Query, QueryCursor, QueryCursorOptions, StreamingIterator, Tree,
};

use super::{Language, Names, Source};

const GRAMMARS: usize = 6;
const NAME: &str = "name";
const DOC: &str = "doc";
const DEFINITION: &str = "definition.";
const REFERENCE: &str = "reference.";
const TYPESCRIPT_TAGS: [&str; 2] = [
    tree_sitter_typescript::TAGS_QUERY,
    tree_sitter_javascript::TAGS_QUERY,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grammar {
    Rust,
    TypeScript,
    Tsx,
    JavaScript,
    Python,
    Go,
}

impl Grammar {
    pub fn of(path: &str) -> Option<Grammar> {
        let (_, extension) = path.rsplit_once('.')?;
        match extension {
            "rs" => Some(Grammar::Rust),
            "ts" | "mts" | "cts" => Some(Grammar::TypeScript),
            "tsx" => Some(Grammar::Tsx),
            "js" | "mjs" | "cjs" | "jsx" => Some(Grammar::JavaScript),
            "py" | "pyi" => Some(Grammar::Python),
            "go" => Some(Grammar::Go),
            _ => None,
        }
    }

    pub fn names(self, source: &Source, is_time_over: &dyn Fn() -> bool) -> Option<Names> {
        let tags = self.tags()?;
        let tree = tags.parse(source.text, is_time_over)?;
        let names = tags.names(self.language(), &tree, source, is_time_over);
        (!is_time_over()).then_some(names)
    }

    fn language(self) -> Language {
        match self {
            Grammar::Rust => Language::Rust,
            Grammar::TypeScript | Grammar::Tsx | Grammar::JavaScript => Language::JavaScript,
            Grammar::Python => Language::Python,
            Grammar::Go => Language::Go,
        }
    }

    fn tags(self) -> Option<&'static Tags> {
        static TAGS: [OnceLock<Option<Tags>>; GRAMMARS] = [const { OnceLock::new() }; GRAMMARS];
        TAGS[self as usize]
            .get_or_init(|| self.compile_tags())
            .as_ref()
    }

    fn compile_tags(self) -> Option<Tags> {
        match self {
            Grammar::Rust => Tags::new(tree_sitter_rust::LANGUAGE, &[tree_sitter_rust::TAGS_QUERY]),
            Grammar::TypeScript => Tags::new(
                tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
                &TYPESCRIPT_TAGS,
            ),
            Grammar::Tsx => Tags::new(tree_sitter_typescript::LANGUAGE_TSX, &TYPESCRIPT_TAGS),
            Grammar::JavaScript => Tags::new(
                tree_sitter_javascript::LANGUAGE,
                &[tree_sitter_javascript::TAGS_QUERY],
            ),
            Grammar::Python => Tags::new(
                tree_sitter_python::LANGUAGE,
                &[tree_sitter_python::TAGS_QUERY],
            ),
            Grammar::Go => Tags::new(tree_sitter_go::LANGUAGE, &[tree_sitter_go::TAGS_QUERY]),
        }
    }
}

struct Tags {
    language: tree_sitter::Language,
    query: Query,
    name: u32,
}

#[derive(Clone, Copy)]
enum Role {
    Definition,
    Reference,
}

impl Tags {
    fn new(language: impl Into<tree_sitter::Language>, queries: &[&str]) -> Option<Tags> {
        let language = language.into();
        let mut query = Query::new(&language, &queries.join("\n"))
            .inspect_err(|error| tracing::warn!(%error, "can't use a grammar's tags"))
            .ok()?;
        query.disable_capture(DOC);
        Some(Tags {
            name: query.capture_index_for_name(NAME)?,
            language,
            query,
        })
    }

    fn parse(&self, text: &str, is_time_over: &dyn Fn() -> bool) -> Option<Tree> {
        let mut parser = Parser::new();
        parser.set_language(&self.language).ok()?;
        let bytes = text.as_bytes();
        let mut rest_from = |byte: usize, _| bytes.get(byte..).unwrap_or_default();
        let mut stop = |_: &_| stop_when(is_time_over());
        let options = ParseOptions::new().progress_callback(&mut stop);
        parser.parse_with_options(&mut rest_from, None, Some(options))
    }

    fn names(
        &self,
        language: Language,
        tree: &Tree,
        source: &Source,
        is_time_over: &dyn Fn() -> bool,
    ) -> Names {
        let mut names = Names::none_in(language);
        let mut stop = |_: &_| stop_when(is_time_over());
        let options = QueryCursorOptions::new().progress_callback(&mut stop);
        let mut cursor = QueryCursor::new();
        let bytes = source.text.as_bytes();
        let mut matches =
            cursor.matches_with_options(&self.query, tree.root_node(), bytes, options);
        while let Some(found) = matches.next() {
            let captures = found.captures();
            let name = captures.iter().find(|capture| capture.index == self.name);
            let role = captures.iter().find_map(|capture| self.role(capture.index));
            let Some((name, role)) = name.zip(role) else {
                continue;
            };
            let text = &source.text[name.node.byte_range()];
            let is_changed = source.is_changed(name.node.start_position().row);
            match role {
                Role::Reference if is_changed => {
                    names.used_in_changed_lines.insert(text.to_string());
                }
                Role::Reference => {}
                Role::Definition => {
                    names.defined.insert(text.to_string());
                    if is_changed {
                        names.defined_in_changed_lines.insert(text.to_string());
                    }
                }
            }
        }
        names
    }

    fn role(&self, capture: u32) -> Option<Role> {
        let capture = self.query.capture_names()[capture as usize];
        if capture.starts_with(DEFINITION) {
            Some(Role::Definition)
        } else if capture.starts_with(REFERENCE) {
            Some(Role::Reference)
        } else {
            None
        }
    }
}

fn stop_when(is_time_over: bool) -> ControlFlow<()> {
    if is_time_over {
        ControlFlow::Break(())
    } else {
        ControlFlow::Continue(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::ops::Range;

    use super::*;

    const EVERY_LINE: Range<usize> = 0..usize::MAX;

    fn read(path: &str, text: &str, changed_lines: &[Range<usize>]) -> Names {
        let source = Source {
            text,
            changed_lines,
        };
        let grammar = Grammar::of(path).expect("the file has no grammar");
        grammar.names(&source, &|| false).expect("nothing was read")
    }

    fn joined(names: &BTreeSet<String>) -> String {
        names
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn defined_and_used(path: &str, text: &str) -> (String, String) {
        let names = read(path, text, &[EVERY_LINE]);
        assert_eq!(names.defined, names.defined_in_changed_lines);
        (joined(&names.defined), joined(&names.used_in_changed_lines))
    }

    fn pair(defined: &str, used: &str) -> (String, String) {
        (defined.to_string(), used.to_string())
    }

    #[test]
    fn reads_rust() {
        let text = "struct Client;\ntrait Send {}\nimpl Send for Client {\n    fn retry(&self) { self.wait(); start(); log!(); }\n}\n";
        assert_eq!(
            defined_and_used("src/client.rs", text),
            pair("Client Send retry", "Send log start wait")
        );
    }

    #[test]
    fn reads_typescript_with_the_tags_of_javascript() {
        let text = "interface Reply { ok: boolean }\nclass Client {\n  retry(reply: Reply) { return send(new Request()); }\n}\nconst wait = () => list.sort();\n";
        for path in ["client.ts", "client.mts", "client.cts", "client.tsx"] {
            assert_eq!(
                defined_and_used(path, text),
                pair("Client Reply retry wait", "Reply Request send sort"),
                "{path}"
            );
        }
    }

    #[test]
    fn reads_tsx_around_its_elements() {
        let text = "export function List(props: Props) {\n  const rows = useRows();\n  return <ul onClick={() => open(rows)}>{rows.map((row) => <Row row={row} />)}</ul>;\n}\n";
        assert_eq!(
            defined_and_used("list.tsx", text),
            pair("List", "Props map open useRows")
        );
    }

    #[test]
    fn reads_javascript() {
        let text = "class Client {\n  constructor() {}\n  retry() { return send(new Request()); }\n}\nfunction wait() {}\nrequire('a');\n";
        for path in ["client.js", "client.mjs", "client.cjs", "client.jsx"] {
            assert_eq!(
                defined_and_used(path, text),
                pair("Client retry wait", "Request send"),
                "{path}"
            );
        }
    }

    #[test]
    fn reads_python() {
        let text =
            "LIMIT = 3\nclass Client:\n    def retry(self):\n        self.wait()\n        send()\n";
        for path in ["client.py", "client.pyi"] {
            assert_eq!(
                defined_and_used(path, text),
                pair("Client LIMIT retry", "send wait"),
                "{path}"
            );
        }
    }

    #[test]
    fn reads_go() {
        let text = "package api\n\ntype Client struct{}\n\nfunc (c *Client) Retry() error {\n\tc.wait()\n\treturn send(Request{})\n}\n";
        assert_eq!(
            defined_and_used("client.go", text),
            pair("Client Retry", "Client Request error send wait")
        );
    }

    #[test]
    fn every_language_has_its_own_names() {
        let language_of = |path: &str| Grammar::of(path).map(Grammar::language);
        assert_eq!(language_of("a.ts"), language_of("a.js"));
        assert_eq!(language_of("a.tsx"), language_of("a.js"));
        let languages = ["a.rs", "a.js", "a.py", "a.go"].map(|path| language_of(path).unwrap());
        assert_eq!(
            languages,
            [
                Language::Rust,
                Language::JavaScript,
                Language::Python,
                Language::Go
            ]
        );
    }

    #[test]
    fn other_files_have_no_grammar() {
        for path in ["README.md", "Makefile", "a.rb", "rs", "src.rs/list", "a.RS"] {
            assert_eq!(Grammar::of(path), None, "{path}");
        }
    }

    #[test]
    fn a_name_is_in_a_changed_line_only_when_its_own_line_changed() {
        let text = "fn one() {\n    send();\n    wait();\n}\nfn two() {}\nfn three() {}\n";
        let names = read("a.rs", text, &[1..2, 4..5]);
        assert_eq!(joined(&names.defined), "one three two");
        assert_eq!(joined(&names.defined_in_changed_lines), "two");
        assert_eq!(joined(&names.used_in_changed_lines), "send");
        let unchanged = read("a.rs", text, &[]);
        assert_eq!(joined(&unchanged.defined), "one three two");
        assert_eq!(joined(&unchanged.defined_in_changed_lines), "");
        assert_eq!(joined(&unchanged.used_in_changed_lines), "");
    }

    #[test]
    fn broken_syntax_keeps_the_names_around_it() {
        let text = "fn one() { send(); }\nfn (((\nfn two() {}\n";
        let names = read("a.rs", text, &[EVERY_LINE]);
        assert!(names.defined.contains("one"), "{names:?}");
        assert!(names.used_in_changed_lines.contains("send"), "{names:?}");
        let nothing = read("a.rs", "}}}} \u{0} ((((", &[EVERY_LINE]);
        assert!(nothing.defined.is_empty());
    }

    #[test]
    fn an_empty_file_has_no_names() {
        assert_eq!(read("a.go", "", &[]), Names::none_in(Language::Go));
    }

    #[test]
    fn nothing_is_read_when_the_time_is_over() {
        let source = Source {
            text: "fn one() {}\n",
            changed_lines: &[],
        };
        assert_eq!(Grammar::Rust.names(&source, &|| true), None);
    }

    #[test]
    fn a_file_that_takes_too_long_stops() {
        let nested = "(".repeat(900_000);
        let source = Source {
            text: &nested,
            changed_lines: &[],
        };
        let checks = std::cell::Cell::new(0);
        let is_time_over = || {
            checks.set(checks.get() + 1);
            checks.get() > 3
        };
        assert_eq!(Grammar::Rust.names(&source, &is_time_over), None);
        assert_eq!(checks.get(), 4);
    }
}
