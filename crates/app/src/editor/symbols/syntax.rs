use std::ops::Range;

use gpui_component::highlighter::LanguageRegistry;
use tako_protocol::language_server::{FileSymbol, MAX_SYMBOLS, SymbolKind, TextPlace, TextSpan};
use tree_sitter::{Node, Parser, Point, Query, QueryCursor, StreamingIterator, Tree};

const RUST: &str = include_str!("tags/rust.scm");
const JAVASCRIPT: &str = include_str!("tags/javascript.scm");
const TYPESCRIPT: &str = include_str!("tags/typescript.scm");
const NAME: &str = "name";
const DEFINITION: &str = "definition.";
const PART_OF_EACH_KIND_OF_NAME: &str = "identifier";
const LONGEST_NAME: usize = 200;

pub struct Syntax {
    tree: Tree,
    pub symbols: Vec<FileSymbol>,
    pub only_passes_on_names: bool,
}

pub fn has_symbols(grammar: &str) -> bool {
    tags(grammar).is_some()
}

fn tags(grammar: &str) -> Option<String> {
    match grammar {
        "rust" => Some(RUST.to_string()),
        "javascript" => Some(JAVASCRIPT.to_string()),
        "typescript" | "tsx" => Some([JAVASCRIPT, TYPESCRIPT].join("\n")),
        _ => None,
    }
}

impl Syntax {
    pub fn read(grammar: &str, text: &str) -> Option<Syntax> {
        let tags = tags(grammar)?;
        let language = LanguageRegistry::singleton().language(grammar)?.language?;
        let mut parser = Parser::new();
        parser.set_language(&language).ok()?;
        let tree = parser.parse(text, None)?;
        let query = Query::new(&language, &tags).ok()?;
        Some(Syntax {
            symbols: definitions(&tree, &query, text),
            only_passes_on_names: only_passes_on_names(tree.root_node()),
            tree,
        })
    }

    pub fn is_a_name(&self, word: &Range<usize>) -> bool {
        let root = self.tree.root_node();
        let found = root.descendant_for_byte_range(word.start, word.end);
        found.is_some_and(|node| {
            node.is_named()
                && node.child_count() == 0
                && node.kind().contains(PART_OF_EACH_KIND_OF_NAME)
        })
    }
}

fn definitions(tree: &Tree, query: &Query, text: &str) -> Vec<FileSymbol> {
    let captures = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), text.as_bytes());
    let mut symbols = Vec::new();
    while let Some(found) = matches.next() {
        let node_of = |is_it: &dyn Fn(&str) -> bool| {
            let mut captured = found.captures().iter();
            captured.find(|capture| is_it(captures[capture.index as usize]))
        };
        let name = node_of(&|capture| capture == NAME);
        let definition = node_of(&|capture| capture.starts_with(DEFINITION));
        if let (Some(name), Some(definition)) = (name, definition) {
            let kind = kind_of(captures[definition.index as usize]);
            symbols.push(symbol(name.node, definition.node, kind, text));
        }
    }
    symbols.sort_by_key(|symbol: &FileSymbol| symbol.at);
    symbols.truncate(MAX_SYMBOLS);
    symbols
}

fn kind_of(capture: &str) -> SymbolKind {
    match capture.trim_start_matches(DEFINITION) {
        "class" => SymbolKind::Class,
        "constant" => SymbolKind::Constant,
        "constructor" => SymbolKind::Constructor,
        "enum" => SymbolKind::Enum,
        "interface" => SymbolKind::Interface,
        "method" => SymbolKind::Method,
        "module" => SymbolKind::Module,
        "struct" => SymbolKind::Struct,
        "trait" => SymbolKind::Trait,
        "type" => SymbolKind::Type,
        "variable" => SymbolKind::Variable,
        _ => SymbolKind::Function,
    }
}

fn symbol(name: Node<'_>, definition: Node<'_>, kind: SymbolKind, text: &str) -> FileSymbol {
    let shown = text.get(name.byte_range()).unwrap_or_default();
    FileSymbol {
        name: shown.chars().take(LONGEST_NAME).collect(),
        kind,
        span: TextSpan {
            start: place(definition.start_position()),
            end: place(definition.end_position()),
        },
        at: place(name.start_position()),
        children: Vec::new(),
    }
}

fn place(point: Point) -> TextPlace {
    let small = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
    TextPlace {
        line: small(point.row),
        column: small(point.column),
    }
}

fn only_passes_on_names(root: Node<'_>) -> bool {
    let mut cursor = root.walk();
    let mut statements = root
        .named_children(&mut cursor)
        .filter(|node| !node.is_extra())
        .peekable();
    statements.peek().is_some() && statements.all(passes_on_names)
}

fn passes_on_names(statement: Node<'_>) -> bool {
    match statement.kind() {
        "export_statement" => statement.child_by_field_name("source").is_some(),
        "use_declaration" => statement
            .named_child(0)
            .is_some_and(|child| child.kind() == "visibility_modifier"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(grammar: &str, text: &str) -> Vec<String> {
        let syntax = Syntax::read(grammar, text).unwrap();
        let symbols = syntax.symbols.iter();
        symbols
            .map(|symbol| format!("{} {:?} {}", symbol.name, symbol.kind, symbol.at.line))
            .collect()
    }

    #[test]
    fn the_flat_list_of_a_rust_file() {
        let text = "const MAX: u8 = 1;\npub trait Backoff {\n    fn delay(&self);\n}\nstruct Fixed { base: u8 }\nimpl Backoff for Fixed {\n    fn delay(&self) { let wait = 1; }\n}\nenum Way { Up }\ntype Id = u8;\nmod tools {}\nstatic ON: bool = true;\nmacro_rules! say { () => {} }\n";
        let expected = [
            "MAX Constant 0",
            "Backoff Trait 1",
            "delay Function 2",
            "Fixed Struct 4",
            "delay Function 6",
            "Way Enum 8",
            "Id Type 9",
            "tools Module 10",
            "ON Constant 11",
            "say Function 12",
        ];
        assert_eq!(listed("rust", text), expected);
    }

    #[test]
    fn the_flat_list_of_a_typescript_file() {
        let text = "export interface Options { tries: number }\nexport class Queue {\n  private items = []\n  constructor() {}\n  async flush() { const batch = 1 }\n}\ntype Batch = {}\nenum Way { Up }\nexport const wait = () => { let inner = 1 }\nvar old = 1\nexport function run() { function help() {} }\nabstract class Base { abstract go(): void }\nnamespace Tools {}\n";
        let expected = [
            "Options Interface 0",
            "Queue Class 1",
            "constructor Constructor 3",
            "flush Method 4",
            "Batch Type 6",
            "Way Enum 7",
            "wait Variable 8",
            "old Variable 9",
            "run Function 10",
            "help Function 10",
            "Base Class 11",
            "go Method 11",
            "Tools Module 12",
        ];
        for grammar in ["typescript", "tsx"] {
            assert_eq!(listed(grammar, text), expected, "{grammar}");
        }
    }

    #[test]
    fn the_flat_list_of_a_javascript_file() {
        let text = "class Queue { constructor() {} flush() {} }\nexport function* all() {}\nconst wait = 1\n";
        let expected = [
            "Queue Class 0",
            "constructor Constructor 0",
            "flush Method 0",
            "all Function 1",
            "wait Variable 2",
        ];
        assert_eq!(listed("javascript", text), expected);
    }

    #[test]
    fn a_file_in_another_language_has_no_list() {
        for grammar in ["markdown", "python", "text", ""] {
            assert!(!has_symbols(grammar), "{grammar}");
            assert!(Syntax::read(grammar, "a").is_none(), "{grammar}");
        }
    }

    #[test]
    fn broken_code_still_has_names() {
        assert_eq!(
            listed("rust", "fn run( {\nstruct A;\n}}}"),
            ["run Function 0", "A Struct 1"]
        );
        assert_eq!(listed("typescript", ""), Vec::<String>::new());
    }

    #[test]
    fn only_a_name_is_a_name() {
        fn is_a_name(grammar: &str, text: &str, word: &str) -> bool {
            let start = text.find(word).unwrap();
            let syntax = Syntax::read(grammar, text).unwrap();
            syntax.is_a_name(&(start..start + word.len()))
        }
        let text = "for (const batch of this.items) { await push<string>(batch, 'text', 12, true) } // note\nclass K { #key = { type } }";
        for name in ["batch", "items", "push", "K", "key", "type"] {
            assert!(is_a_name("typescript", text, name), "{name}");
        }
        for other in [
            "for", "const", "of", "this", "await", "string", "text", "12", "true", "note", "class",
        ] {
            assert!(!is_a_name("typescript", text, other), "{other}");
        }
        let text = "impl Wait for Fixed { fn delay(&self) -> u32 { self.base + sleep!(wait) } }";
        for name in ["Wait", "Fixed", "delay", "base", "sleep", "wait"] {
            assert!(is_a_name("rust", text, name), "{name}");
        }
        for other in ["impl", "for", "fn", "self", "u32"] {
            assert!(!is_a_name("rust", text, other), "{other}");
        }
    }

    #[test]
    fn a_file_that_only_passes_on_names_says_so() {
        fn passes(grammar: &str, text: &str) -> bool {
            Syntax::read(grammar, text).unwrap().only_passes_on_names
        }
        let note = "// The words of the app\n";
        assert!(passes(
            "typescript",
            &format!("{note}export * from './sync'\nexport {{ a }} from './b'\n")
        ));
        assert!(passes(
            "rust",
            "pub use crate::sync::*;\npub(crate) use a::b;\n"
        ));
        for text in [
            "",
            note,
            "import { a } from './b'\n",
            "export const a = 1\n",
            "a()\n",
        ] {
            assert!(!passes("typescript", text), "{text}");
        }
        assert!(!passes("rust", "use a::b;\n"));
    }
}
