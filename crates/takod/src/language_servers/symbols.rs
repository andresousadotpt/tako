use lsp_types::{DocumentSymbol, DocumentSymbolResponse, SymbolInformation, SymbolKind as Kind};
use tako_protocol::language_server::{
    FileSymbol, Language, MAX_SYMBOLS, SymbolKind, TextPlace, TextSpan,
};

use super::documents::Lines;

const LONGEST_NAME: usize = 200;
const DEEPEST: usize = 16;
const TYPE_KEYWORD: &str = "type";
const CALLBACK: &str = " callback";
const FUNCTION_WITH_NO_NAME: &str = "<function>";

pub fn file_symbols(
    language: Language,
    answer: Option<DocumentSymbolResponse>,
    text: &str,
) -> Vec<FileSymbol> {
    let reader = Reader {
        language,
        lines: Lines::of(text),
    };
    let mut symbols = match answer {
        None => Vec::new(),
        Some(DocumentSymbolResponse::Nested(symbols)) => reader.all(symbols, Around::Declarations),
        Some(DocumentSymbolResponse::Flat(symbols)) => symbols
            .into_iter()
            .filter_map(|symbol| reader.flat(symbol))
            .collect(),
    };
    keep_the_outermost(&mut symbols);
    symbols
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Around {
    Declarations,
    Code,
}

struct Reader<'a> {
    language: Language,
    lines: Lines<'a>,
}

impl Reader<'_> {
    fn all(&self, symbols: Vec<DocumentSymbol>, around: Around) -> Vec<FileSymbol> {
        let mut read: Vec<FileSymbol> = symbols
            .into_iter()
            .flat_map(|symbol| self.nested(symbol, around))
            .collect();
        read.sort_by_key(|symbol| symbol.span.start);
        read
    }

    fn nested(&self, symbol: DocumentSymbol, around: Around) -> Vec<FileSymbol> {
        let inside = if around == Around::Declarations && holds_declarations(symbol.kind) {
            Around::Declarations
        } else {
            Around::Code
        };
        let children = self.all(symbol.children.unwrap_or_default(), inside);
        let is_local = around == Around::Code
            && (is_variable(symbol.kind) || (has_no_name(&symbol.name) && children.is_empty()));
        let found = (!is_local)
            .then(|| {
                self.symbol(
                    &symbol.name,
                    symbol.kind,
                    symbol.range,
                    symbol.selection_range,
                )
            })
            .flatten();
        match found {
            Some(found) => vec![FileSymbol { children, ..found }],
            None => children,
        }
    }

    fn flat(&self, symbol: SymbolInformation) -> Option<FileSymbol> {
        let range = symbol.location.range;
        self.symbol(&symbol.name, symbol.kind, range, range)
    }

    fn symbol(
        &self,
        name: &str,
        kind: Kind,
        range: lsp_types::Range,
        name_range: lsp_types::Range,
    ) -> Option<FileSymbol> {
        let span = TextSpan {
            start: self.lines.place(range.start)?,
            end: self.lines.place(range.end).unwrap_or(self.lines.end()),
        };
        let at = self.lines.place(name_range.start)?;
        let name = shown_name(name);
        (span.contains(at) && !name.is_empty()).then(|| FileSymbol {
            name,
            kind: symbol_kind(self.language, kind, self.words_before(span, at)),
            span,
            at,
            children: Vec::new(),
        })
    }

    fn words_before(&self, span: TextSpan, at: TextPlace) -> &str {
        let before_the_name = TextSpan {
            start: span.start,
            end: at,
        };
        self.lines.on_one_line(before_the_name).unwrap_or_default()
    }
}

pub fn symbol_kind(language: Language, kind: Kind, words_before: &str) -> SymbolKind {
    let is_rust = language == Language::Rust;
    match kind {
        Kind::CLASS if says_type(words_before) => SymbolKind::Type,
        Kind::CLASS => SymbolKind::Class,
        Kind::CONSTANT => SymbolKind::Constant,
        Kind::CONSTRUCTOR => SymbolKind::Constructor,
        Kind::ENUM => SymbolKind::Enum,
        Kind::ENUM_MEMBER if is_rust => SymbolKind::Variant,
        Kind::ENUM_MEMBER => SymbolKind::EnumMember,
        Kind::FIELD => SymbolKind::Field,
        Kind::FUNCTION => SymbolKind::Function,
        Kind::INTERFACE if is_rust => SymbolKind::Trait,
        Kind::INTERFACE => SymbolKind::Interface,
        Kind::METHOD => SymbolKind::Method,
        Kind::FILE | Kind::MODULE | Kind::PACKAGE => SymbolKind::Module,
        Kind::NAMESPACE => SymbolKind::Namespace,
        Kind::OBJECT if is_rust => SymbolKind::Impl,
        Kind::PROPERTY => SymbolKind::Property,
        Kind::STRUCT => SymbolKind::Struct,
        Kind::TYPE_PARAMETER => SymbolKind::Type,
        _ => SymbolKind::Variable,
    }
}

fn says_type(words: &str) -> bool {
    words.split_whitespace().any(|word| word == TYPE_KEYWORD)
}

fn holds_declarations(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::CLASS
            | Kind::ENUM
            | Kind::INTERFACE
            | Kind::MODULE
            | Kind::NAMESPACE
            | Kind::OBJECT
            | Kind::PACKAGE
            | Kind::STRUCT
    )
}

fn is_variable(kind: Kind) -> bool {
    matches!(kind, Kind::VARIABLE | Kind::CONSTANT)
}

pub fn has_no_name(name: &str) -> bool {
    name.ends_with(CALLBACK) || name == FUNCTION_WITH_NO_NAME
}

pub fn shown_name(name: &str) -> String {
    on_one_line(name, LONGEST_NAME)
}

pub fn on_one_line(text: &str, longest: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .join(" ")
        .chars()
        .filter(|letter| !letter.is_control())
        .take(longest)
        .collect()
}

fn keep_the_outermost(symbols: &mut Vec<FileSymbol>) {
    let mut on_each_level = Vec::new();
    count(symbols, 0, &mut on_each_level);
    let mut total = 0;
    let levels = on_each_level
        .iter()
        .take(DEEPEST)
        .take_while(|on_the_level| {
            total += **on_the_level;
            total <= MAX_SYMBOLS
        })
        .count();
    symbols.truncate(MAX_SYMBOLS);
    cut_below(symbols, levels.max(1));
}

fn count(symbols: &[FileSymbol], level: usize, on_each_level: &mut Vec<usize>) {
    if symbols.is_empty() {
        return;
    }
    if on_each_level.len() == level {
        on_each_level.push(0);
    }
    on_each_level[level] += symbols.len();
    for symbol in symbols {
        count(&symbol.children, level + 1, on_each_level);
    }
}

fn cut_below(symbols: &mut [FileSymbol], levels: usize) {
    for symbol in symbols {
        if levels == 1 {
            symbol.children.clear();
        } else {
            cut_below(&mut symbol.children, levels - 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const QUEUE: &str = "export class SyncQueue {\n  async flush() {\n    const batches = 1\n    batches.map(() => 1)\n  }\n}\nexport type Batch = {}\n";

    fn range(start: (u32, u32), end: (u32, u32)) -> Value {
        json!({
            "start": { "line": start.0, "character": start.1 },
            "end": { "line": end.0, "character": end.1 },
        })
    }

    fn symbol(name: &str, kind: Kind, span: Value, at: (u32, u32), children: &[Value]) -> Value {
        json!({
            "name": name,
            "kind": kind,
            "range": span,
            "selectionRange": range(at, at),
            "children": children,
        })
    }

    fn on_line(name: &str, kind: Kind, line: u32, children: &[Value]) -> Value {
        symbol(name, kind, range((line, 0), (line, 9)), (line, 0), children)
    }

    fn read(language: Language, symbols: &[Value], text: &str) -> Vec<FileSymbol> {
        let answer = serde_json::from_value(json!(symbols)).unwrap();
        file_symbols(language, Some(answer), text)
    }

    fn outline(symbols: &[FileSymbol]) -> Vec<String> {
        symbols
            .iter()
            .flat_map(|symbol| {
                let children = outline(&symbol.children).into_iter();
                let below = children.map(|child| format!("  {child}"));
                [format!("{} {:?}", symbol.name, symbol.kind)]
                    .into_iter()
                    .chain(below)
            })
            .collect()
    }

    fn typescript(symbols: &[Value]) -> Vec<String> {
        outline(&read(Language::Typescript, symbols, QUEUE))
    }

    #[test]
    fn local_variables_and_callbacks_are_left_out() {
        let batches = on_line("batches", Kind::VARIABLE, 2, &[]);
        let callback = on_line("batches.map() callback", Kind::FUNCTION, 3, &[]);
        let span = range((1, 2), (4, 3));
        let flush = symbol("flush", Kind::METHOD, span, (1, 8), &[batches, callback]);
        let span = range((0, 0), (5, 1));
        let queue = symbol("SyncQueue", Kind::CLASS, span, (0, 13), &[flush]);
        assert_eq!(typescript(&[queue]), ["SyncQueue Class", "  flush Method"]);
    }

    #[test]
    fn a_name_inside_a_local_variable_moves_up() {
        let on_error = on_line("onError", Kind::PROPERTY, 3, &[]);
        let callback = on_line("useRetry() callback", Kind::FUNCTION, 3, &[on_error]);
        let state = on_line("state", Kind::VARIABLE, 3, &[callback]);
        let banner = on_line("Banner", Kind::FUNCTION, 1, &[state]);
        let shown = [
            "Banner Function",
            "  useRetry() callback Function",
            "    onError Property",
        ];
        assert_eq!(typescript(&[banner]), shown);
    }

    #[test]
    fn a_variable_of_a_module_stays() {
        let inside = on_line("n", Kind::VARIABLE, 1, &[]);
        let outside = on_line("MAX", Kind::VARIABLE, 0, &[]);
        let module = on_line("N", Kind::MODULE, 1, &[inside]);
        let shown = ["MAX Variable", "N Module", "  n Variable"];
        assert_eq!(typescript(&[module, outside]), shown);
    }

    #[test]
    fn each_language_has_its_own_words() {
        let kinds = [
            Kind::INTERFACE,
            Kind::OBJECT,
            Kind::ENUM_MEMBER,
            Kind::TYPE_PARAMETER,
        ];
        let symbols = kinds.map(|kind| on_line("a", kind, 0, &[]));
        let words = |language| {
            let read = read(language, &symbols, QUEUE);
            read.iter().map(|symbol| symbol.kind).collect::<Vec<_>>()
        };
        use SymbolKind::{EnumMember, Impl, Interface, Trait, Type, Variable, Variant};
        assert_eq!(words(Language::Rust), [Trait, Impl, Variant, Type]);
        assert_eq!(
            words(Language::Typescript),
            [Interface, Variable, EnumMember, Type]
        );
    }

    #[test]
    fn a_type_that_tsc_calls_a_class_is_a_type() {
        let batch = symbol("Batch", Kind::CLASS, range((6, 0), (6, 22)), (6, 12), &[]);
        assert_eq!(typescript(&[batch]), ["Batch Type"]);
    }

    #[test]
    fn a_place_outside_the_file_is_left_out_and_an_end_is_cut() {
        let gone = on_line("gone", Kind::FUNCTION, 99, &[]);
        let span = range((1, 0), (99, 0));
        let long = symbol("long", Kind::FUNCTION, span, (1, 8), &[]);
        let span = range((1, 0), (1, 5));
        let name_elsewhere = symbol("elsewhere", Kind::FUNCTION, span, (3, 0), &[]);
        let read = read(Language::Typescript, &[gone, long, name_elsewhere], QUEUE);
        assert_eq!(outline(&read), ["long Function"]);
        assert_eq!((read[0].span.end.line, read[0].span.end.column), (7, 0));
    }

    #[test]
    fn a_name_is_one_short_line() {
        let name = format!("a\n\u{7} {}", "é".repeat(LONGEST_NAME));
        let symbols = [
            on_line(&name, Kind::FUNCTION, 0, &[]),
            on_line(" \n", Kind::FUNCTION, 1, &[]),
        ];
        let read = read(Language::Rust, &symbols, QUEUE);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name.chars().count(), LONGEST_NAME);
        assert!(read[0].name.starts_with("a  é"));
    }

    #[test]
    fn a_flat_answer_and_none_work() {
        let place = json!({ "uri": "file:///a.rs", "range": range((1, 0), (1, 4)) });
        let flat = json!({ "name": "delay", "kind": Kind::FUNCTION, "location": place });
        assert_eq!(typescript(&[flat]), ["delay Function"]);
        assert_eq!(file_symbols(Language::Rust, None, QUEUE), []);
    }

    #[test]
    fn with_too_many_names_the_innermost_ones_go() {
        let inner = vec![on_line("inner", Kind::FIELD, 1, &[]); 3];
        let outer = vec![on_line("outer", Kind::STRUCT, 1, &inner); MAX_SYMBOLS / 2];
        let read_outer = read(Language::Rust, &outer, QUEUE);
        assert_eq!(read_outer.len(), MAX_SYMBOLS / 2);
        assert!(read_outer.iter().all(|symbol| symbol.children.is_empty()));
        let top = vec![on_line("top", Kind::STRUCT, 1, &[]); MAX_SYMBOLS + 1];
        assert_eq!(read(Language::Rust, &top, QUEUE).len(), MAX_SYMBOLS);
    }

    #[test]
    fn a_very_deep_tree_is_cut() {
        let mut deep = on_line("deep", Kind::STRUCT, 1, &[]);
        for _ in 0..DEEPEST + 5 {
            deep = on_line("deep", Kind::STRUCT, 1, &[deep]);
        }
        assert_eq!(typescript(&[deep]).len(), DEEPEST);
    }
}
