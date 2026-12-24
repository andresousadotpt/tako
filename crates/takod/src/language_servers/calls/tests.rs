use std::path::Path;
use std::sync::Mutex;

use lsp_types::{SymbolKind, Url};

use super::*;

const FILE: &str = "/work/retry.rs";

struct OneFile(Mutex<Arc<str>>);

impl OneFile {
    fn new(text: &str) -> OneFile {
        OneFile(Mutex::new(Arc::from(text)))
    }

    fn becomes(&self, text: &str) {
        *self.0.lock().unwrap() = Arc::from(text);
    }
}

impl Files for OneFile {
    fn open_text(&self, path: &Path) -> Option<Arc<str>> {
        (path == Path::new(FILE)).then(|| Arc::clone(&self.0.lock().unwrap()))
    }

    fn shown_path(&self, path: &Path) -> PathBuf {
        path.to_path_buf()
    }
}

fn range(line: u32, start: u32, end: u32) -> Range {
    Range::new(Position::new(line, start), Position::new(line, end))
}

fn function(name: &str, url: &str, named_at: Range) -> CallHierarchyItem {
    CallHierarchyItem {
        name: name.to_string(),
        kind: SymbolKind::FUNCTION,
        tags: None,
        detail: None,
        uri: Url::parse(url).unwrap(),
        range: named_at,
        selection_range: named_at,
        data: None,
    }
}

fn found(name: &str, named_at: Range) -> Vec<Found> {
    let function = function(name, &format!("file://{FILE}"), named_at);
    Found::new(function, None).into_iter().collect()
}

#[test]
fn a_call_has_the_place_of_its_functions_name() {
    let files = OneFile::new("\n/* 🐙 */ fn retry() {}\n");
    let calls = KeptCalls::default().keep(&[], found("retry", range(1, 12, 17)), &files);
    assert!(calls.function.is_some());
    let place = |column| TextPlace { line: 1, column };
    let at = TextSpan {
        start: place(14),
        end: place(19),
    };
    assert_eq!((calls.calls[0].at, calls.total), (at, 1));
    assert_eq!(calls.calls[0].name, "retry");
}

#[test]
fn a_file_that_calls_has_no_name_in_its_text() {
    let files = OneFile::new("retry();\n");
    let file = found("start.ts", range(0, 0, 0));
    let at = KeptCalls::default().keep(&[], file, &files).calls[0].at;
    assert_eq!(at.start, at.end);
}

#[test]
fn a_file_that_calls_has_the_place_of_its_first_call() {
    let caller = |named_at| {
        let call = CallHierarchyIncomingCall {
            from: function("start.ts", &format!("file://{FILE}"), named_at),
            from_ranges: vec![range(2, 6, 11), range(4, 0, 5)],
        };
        Found::caller(call).unwrap().at
    };
    assert_eq!(caller(range(0, 0, 0)), Position::new(2, 6));
    assert_eq!(caller(range(1, 3, 8)), Position::new(1, 3));
}

#[test]
fn a_function_that_isnt_in_a_file_is_left_out() {
    let bundled = function("push", "bundled:///lib.d.ts", range(0, 0, 4));
    assert!(Found::new(bundled, None).is_none());
    let nameless = function("\n", &format!("file://{FILE}"), range(0, 0, 4));
    assert!(Found::new(nameless, None).is_none());
}

#[test]
fn a_name_has_a_limit() {
    let long = found(&"a".repeat(5_000), range(0, 0, 4));
    assert_eq!(long[0].name.len(), 200);
}

#[test]
fn a_function_shows_once_and_too_many_are_counted_and_cut() {
    let calls = KeptCalls::default();
    let files = OneFile::new("");
    let twice = [
        found("a", range(0, 0, 1)),
        found("b", range(1, 0, 1)),
        found("a", range(0, 0, 1)),
    ];
    let names = |found: FoundCalls| {
        let names = found.calls.into_iter().map(|call| call.name);
        names.collect::<Vec<_>>()
    };
    assert_eq!(names(calls.keep(&[], twice.concat(), &files)), ["a", "b"]);
    let many = (0..1_204).flat_map(|line| found("a", range(line, 0, 1)));
    let many = calls.keep(&[], many.collect(), &files);
    assert_eq!((many.total, many.calls.len()), (1_204, MAX_CALLS));
}

#[test]
fn a_function_that_moved_is_not_asked_about() {
    let files = OneFile::new("fn retry() {}\n");
    let calls = KeptCalls::default();
    let id = calls
        .keep(&[], found("retry", range(0, 3, 8)), &files)
        .calls[0]
        .id;
    files.becomes("fn retry(tries: u32) {}\n");
    assert!(calls.find(id, &files).is_some());
    files.becomes("\nfn retry() {}\n");
    assert!(calls.find(id, &files).is_none());
}

#[test]
fn the_function_you_asked_about_is_kept_too() {
    let files = OneFile::new("fn retry() {}\n");
    let retry = function("retry", &format!("file://{FILE}"), range(0, 3, 8));
    let calls = KeptCalls::default();
    let none = calls.keep(&[retry.clone(), retry], Vec::new(), &files);
    let id = none.function.unwrap();
    assert_eq!(calls.find(id, &files).unwrap().len(), 2);
    files.becomes("fn again() {}\n");
    assert!(calls.find(id, &files).is_none());
}

#[test]
fn the_oldest_calls_are_forgotten() {
    let files = OneFile::new("");
    let calls = KeptCalls::default();
    let first = calls.keep(&[], found("a", range(0, 0, 1)), &files).calls[0].id;
    let many = |_| {
        let many = (0..500).flat_map(|line| found("a", range(line, 0, 1)));
        calls.keep(&[], many.collect(), &files).calls[0].id
    };
    let later: Vec<CallId> = (0..9).map(many).collect();
    assert!(calls.find(first, &files).is_some());
    many(9);
    assert!(calls.find(first, &files).is_none());
    assert!(calls.find(later[1], &files).is_some());
}
