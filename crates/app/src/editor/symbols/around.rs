use gpui::SharedString;
use tako_protocol::language_server::{FileSymbol, TextPlace};

const MOST_NAMES: usize = 3;
const LEFT_OUT: &str = "…";

pub fn indexes_around(symbols: &[FileSymbol], caret: TextPlace) -> Vec<usize> {
    let mut path = Vec::new();
    let mut level = symbols;
    while let Some(index) = level.iter().rposition(|symbol| symbol.span.contains(caret)) {
        path.push(index);
        level = &level[index].children;
    }
    path
}

pub fn names_around(symbols: &[FileSymbol], caret: TextPlace) -> Vec<SharedString> {
    let mut level = symbols;
    let names: Vec<SharedString> = indexes_around(symbols, caret)
        .into_iter()
        .map(|index| {
            let symbol = &level[index];
            level = &symbol.children;
            symbol.name.clone().into()
        })
        .collect();
    let left_out = names.len().saturating_sub(MOST_NAMES);
    let start = (left_out > 0).then(|| LEFT_OUT.into());
    start
        .into_iter()
        .chain(names.into_iter().skip(left_out))
        .collect()
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::{SymbolKind, TextSpan};

    use super::*;

    fn symbol(name: &str, lines: (u32, u32), children: Vec<FileSymbol>) -> FileSymbol {
        let at = |line, column| TextPlace { line, column };
        FileSymbol {
            name: name.to_string(),
            kind: SymbolKind::Function,
            span: TextSpan {
                start: at(lines.0, 0),
                end: at(lines.1, 1),
            },
            at: at(lines.0, 0),
            children,
        }
    }

    fn names(symbols: &[FileSymbol], line: u32, column: u32) -> Vec<String> {
        let names = names_around(symbols, TextPlace { line, column });
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_names_go_from_the_outermost_to_the_innermost() {
        let flush = symbol("flush", (3, 5), Vec::new());
        let queue = symbol("SyncQueue", (1, 9), vec![flush]);
        let symbols = [queue, symbol("run", (11, 12), Vec::new())];
        assert_eq!(names(&symbols, 4, 0), ["SyncQueue", "flush"]);
        assert_eq!(names(&symbols, 5, 1), ["SyncQueue", "flush"]);
        assert_eq!(names(&symbols, 5, 2), ["SyncQueue"]);
        assert_eq!(names(&symbols, 11, 0), ["run"]);
        assert_eq!(names(&symbols, 10, 0), Vec::<String>::new());
    }

    #[test]
    fn in_a_flat_list_only_the_innermost_name_shows() {
        let symbols = [
            symbol("Backoff", (1, 5), Vec::new()),
            symbol("delay", (2, 3), Vec::new()),
        ];
        assert_eq!(names(&symbols, 2, 5), ["delay"]);
        assert_eq!(names(&symbols, 4, 0), ["Backoff"]);
    }

    #[test]
    fn a_long_path_keeps_its_last_three_names() {
        let deep = ["d", "c", "b", "a"]
            .into_iter()
            .fold(Vec::new(), |inside, name| {
                vec![symbol(name, (1, 9), inside)]
            });
        assert_eq!(names(&deep, 4, 0), ["…", "b", "c", "d"]);
        assert_eq!(names(&deep[0].children, 4, 0), ["b", "c", "d"]);
    }
}
