use gpui::Keystroke;

use super::*;
use crate::actions;

const LOOP: &str = "export function run() {\n  for (const a of all) {\n    call(a)\n    call(a)\n  }\n}\n\nrun()\n";

fn on_a_german_keyboard(mut keys: Keystroke) -> Keystroke {
    let moved = match keys.key.as_str() {
        "[" => "ö",
        "]" => "ä",
        other => other,
    };
    keys.key = moved.to_string();
    keys
}

impl Repo {
    fn open_the_loop(line: u32, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::open(&[("lib/net.ts", Some(line))], cx);
        fs::write(repo.file("lib/net.ts"), LOOP).unwrap();
        repo.click("path-0-0", cx);
        repo
    }

    fn folded(&self, cx: &mut TestAppContext) -> Vec<usize> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let text = editor.shown_file().unwrap().text.read(cx);
            let folded = text.display_map().folded_ranges().iter();
            folded.map(|block| block.start_line).collect()
        })
    }
}

#[gpui::test]
fn the_keys_fold_and_unfold_the_block_around_your_caret(cx: &mut TestAppContext) {
    let repo = Repo::open_the_loop(3, cx);
    repo.press("alt-cmd-[", cx);
    assert_eq!(repo.folded(cx), [1]);
    assert_eq!(repo.caret(cx), (1, 24));
    repo.press("alt-cmd-[", cx);
    assert_eq!(repo.folded(cx), [0, 1]);
    assert_eq!(repo.caret(cx), (0, 23));
    repo.press("alt-cmd-]", cx);
    assert_eq!(repo.folded(cx), [1]);
    assert_eq!(repo.text(cx).as_deref(), Some(LOOP));
}

#[gpui::test]
fn on_a_german_keyboard_other_keys_fold_and_unfold(cx: &mut TestAppContext) {
    let repo = Repo::open_the_loop(3, cx);
    cx.update(|cx| actions::bind_the_fold_keys(on_a_german_keyboard, cx));
    repo.press("alt-cmd-ö", cx);
    assert_eq!(repo.folded(cx), [1]);
    repo.press("alt-cmd-ä", cx);
    assert_eq!(repo.folded(cx), Vec::<usize>::new());
}

#[gpui::test]
fn outside_every_block_the_keys_do_nothing(cx: &mut TestAppContext) {
    let repo = Repo::open_the_loop(8, cx);
    repo.press("alt-cmd-[ alt-cmd-]", cx);
    assert_eq!(repo.folded(cx), Vec::<usize>::new());
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
}

#[gpui::test]
fn opening_a_hidden_line_unfolds_its_block(cx: &mut TestAppContext) {
    let repo = Repo::open_the_loop(3, cx);
    repo.press("alt-cmd-[", cx);
    repo.click("path-0-0", cx);
    assert_eq!(repo.folded(cx), Vec::<usize>::new());
    assert_eq!(repo.caret(cx), (2, 0));
}

#[gpui::test]
fn plain_text_has_no_blocks(cx: &mut TestAppContext) {
    let repo = Repo::open_the_loop(3, cx);
    let long_line = format!("{LOOP}// {}\n", "a".repeat(10_001));
    fs::write(repo.file("lib/time.ts"), long_line).unwrap();
    repo.open_path(repo.file("lib/time.ts"), cx);
    repo.press("down down alt-cmd-[", cx);
    assert_eq!(repo.folded(cx), Vec::<usize>::new());
}
