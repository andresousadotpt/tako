use std::path::PathBuf;

use tako_protocol::language_server::{FunctionCall, TextPlace, TextSpan};

use super::tree::Row;
use super::*;
use crate::editor::folders::SessionFolders;

fn functions(names: &[&str]) -> Vec<FunctionCall> {
    let at = TextPlace { line: 4, column: 0 };
    let function = |name: &&str| FunctionCall {
        id: CallId(1),
        name: name.to_string(),
        path: PathBuf::from("/lib/lib.es5.d.ts"),
        at: TextSpan { start: at, end: at },
    };
    names.iter().map(function).collect()
}

fn calls(names: &[&str], total: usize) -> tree::Calls {
    let mut calls = tree::Calls::new(functions(names), total, &SessionFolders::default());
    for call in &mut calls.calls {
        call.level = Level::Closed;
    }
    calls
}

fn callers(names: &[&str]) -> Tree {
    Tree::new(calls(names, names.len()), CallDirection::Callers)
}

fn shown(tree: &Tree) -> Vec<String> {
    let rows = tree.rows().iter().map(|row| match row {
        Row::Call(path) => {
            let call = tree.call(path).unwrap();
            let mark = if tree.picked() == path { ">" } else { " " };
            let level = "  ".repeat(path.len());
            format!("{mark}{level}{}", call.function.name)
        }
        Row::Note { level, text } => format!("   {}{text}", "  ".repeat(*level)),
    });
    rows.collect()
}

#[test]
fn a_function_outside_the_folders_shows_its_file_and_is_the_last_level() {
    let calls = tree::Calls::new(functions(&["splice"]), 1, &SessionFolders::default());
    let splice = &calls.calls[0];
    assert_eq!((&*splice.place, &splice.badge), ("lib.es5.d.ts:5", &None));
    assert_eq!(splice.level.is_open(), None);
}

#[test]
fn a_level_shows_under_its_call_and_goes_when_it_closes() {
    let mut tree = callers(&["startSync", "saveNow"]);
    tree.set_level(
        &[0],
        Level::Loading {
            _answer: Task::ready(()),
        },
    );
    let loading = [">  startSync", "     Finding callers…", "   saveNow"];
    assert_eq!(shown(&tree), loading);
    tree.set_level(&[0], Level::loaded(calls(&["main", "onReconnect"], 2)));
    tree.step_in();
    let open = [
        "   startSync",
        ">    main",
        "     onReconnect",
        "   saveNow",
    ];
    assert_eq!(shown(&tree), open);
    tree.close(&[0]);
    assert_eq!(shown(&tree), [">  startSync", "   saveNow"]);
    tree.open(&[0]);
    assert_eq!(tree.rows().len(), 4);
}

#[test]
fn an_empty_level_is_the_last_one() {
    let mut tree = callers(&["main"]);
    tree.set_level(&[0], Level::loaded(calls(&[], 0)));
    assert_eq!(tree.call(&[0]).unwrap().level.is_open(), None);
    assert_eq!(shown(&tree), [">  main"]);
}

#[test]
fn up_and_down_skip_the_notes_and_stop_at_the_ends() {
    let mut tree = callers(&["a", "b"]);
    tree.set_level(&[0], Level::Failed(labels::NO_ANSWER.into()));
    let rows_picked = [1, 1, -1, -1].map(|step| {
        tree.move_by_one(step);
        tree.picked_row()
    });
    assert_eq!(rows_picked, [2, 2, 0, 0]);
}

#[test]
fn a_cut_level_says_how_many_it_shows() {
    let mut tree = Tree::new(calls(&["a"], 1_204), CallDirection::Callers);
    assert_eq!(tree.count(), "1 of 1,204");
    assert_eq!(shown(&tree)[1], "   Shows 1 of 1,204.");
    tree.set_level(&[0], Level::loaded(calls(&["b"], 700)));
    assert_eq!(shown(&tree)[2], "     Shows 1 of 700.");
}
