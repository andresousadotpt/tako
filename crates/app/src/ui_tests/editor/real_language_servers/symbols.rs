use super::*;

struct Expected {
    tree: &'static [&'static str],
    flush: (u32, u32),
}

fn folded_lines(editor: &EditorView, cx: &App) -> Vec<usize> {
    let text = editor.shown_file().unwrap().text.read(cx);
    let folded = text.display_map().folded_ranges().iter();
    folded.map(|block| block.start_line).collect()
}

fn opens_a_symbol_and_folds_it(sample: &Sample, expected: &Expected, cx: &mut TestAppContext) {
    let project = sample.open(cx);
    let (tools, _) = sample.files[1];
    project.open_file(tools, cx);
    project.press("cmd-up shift-cmd-o", cx);
    let tree = expected.tree.iter().map(ToString::to_string).collect();
    project.wait_to_read(Some(tree), cx, |editor, cx| editor.tree_text(cx));
    project.type_text("flush", cx);
    project.press("enter", cx);
    project.wait_to_be_at(tools, expected.flush, cx);

    let line = expected.flush.0 as usize;
    project.press("down alt-cmd-[", cx);
    assert_eq!(project.read(cx, folded_lines), [line]);
    project.press("alt-cmd-]", cx);
    assert_eq!(project.read(cx, folded_lines), Vec::<usize>::new());
}

#[gpui::test]
#[ignore = "needs rust-analyzer on your PATH"]
fn the_keys_open_a_symbol_of_rust_analyzer_and_fold_it(cx: &mut TestAppContext) {
    let expected = Expected {
        tree: &[
            "> Queue struct",
            "    size field",
            "  impl Queue impl",
            "    flush method",
            "  delay function",
        ],
        flush: (5, 11),
    };
    opens_a_symbol_and_folds_it(&RUST, &expected, cx);
}

#[gpui::test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn the_keys_open_a_symbol_of_tsc_and_fold_it(cx: &mut TestAppContext) {
    let expected = Expected {
        tree: &[
            "> Queue class",
            "    size property",
            "    flush method",
            "  delay function",
        ],
        flush: (3, 2),
    };
    opens_a_symbol_and_folds_it(&TYPESCRIPT, &expected, cx);
}
