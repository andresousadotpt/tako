use gpui::{Action, KeyBinding, actions};
use gpui_component::input::{Replace, ReplaceAll, ReplaceNext};

use super::*;

actions!(search_tests, [SearchAllFiles]);

const THREE_TIMES: &str = "wait one\nWait two\nwaiting three\n";

impl Repo {
    fn with_a_search(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_two_files(cx);
        fs::write(repo.file("lib/net.ts"), THREE_TIMES).unwrap();
        repo.click("path-0-0", cx);
        repo.press("cmd-f", cx);
        repo.type_text("wait", cx);
        repo
    }

    fn matches(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let text = editor.shown_file()?.text.read(cx);
            let search = text.search_session();
            search.open.then(|| search.matcher.label())
        })
    }

    fn offers_replace(&self, cx: &mut TestAppContext) -> bool {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let text = editor.shown_file().unwrap().text.read(cx);
            text.search_session().replace_mode
        })
    }

    fn run(&self, action: impl Action, cx: &mut TestAppContext) {
        let window = self.harness.window(cx).into();
        cx.dispatch_action(window, action);
        cx.run_until_parked();
    }

    fn replace_with(&self, text: &str, cx: &mut TestAppContext) {
        self.run(Replace, cx);
        self.type_text(text, cx);
    }
}

#[gpui::test]
fn enter_goes_through_the_matches(cx: &mut TestAppContext) {
    let repo = Repo::with_a_search(cx);
    assert_eq!(repo.matches(cx).as_deref(), Some("1/3"));
    repo.press("enter", cx);
    assert_eq!(repo.matches(cx).as_deref(), Some("2/3"));
    repo.press("shift-enter", cx);
    assert_eq!(repo.matches(cx).as_deref(), Some("1/3"));
    assert_eq!(repo.text(cx).as_deref(), Some(THREE_TIMES));
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
}

#[gpui::test]
fn it_opens_with_the_text_you_selected(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.press("shift-right shift-right shift-right cmd-f", cx);
    assert_eq!(repo.matches(cx).as_deref(), Some("1/1"));
}

#[gpui::test]
fn esc_closes_it_and_you_type_in_the_file_again(cx: &mut TestAppContext) {
    let repo = Repo::with_a_search(cx);
    repo.press("escape", cx);
    assert_eq!(repo.matches(cx), None);
    assert!(repo.sees("editor", cx));
    repo.type_text("new ", cx);
    assert!(repo.text(cx).unwrap().contains("new "));
}

#[gpui::test]
fn replace_all_leaves_unsaved_text(cx: &mut TestAppContext) {
    let repo = Repo::with_a_search(cx);
    repo.replace_with("sleep", cx);
    repo.run(ReplaceAll, cx);
    let replaced = "sleep one\nsleep two\nsleeping three\n";
    assert_eq!(repo.text(cx).as_deref(), Some(replaced));
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
    let path = repo.file("lib/net.ts");
    assert_eq!(fs::read_to_string(&path).unwrap(), THREE_TIMES);
    repo.press("cmd-s", cx);
    assert_eq!(fs::read_to_string(&path).unwrap(), replaced);
}

#[gpui::test]
fn replace_changes_one_match_and_close_asks(cx: &mut TestAppContext) {
    let repo = Repo::with_a_search(cx);
    repo.replace_with("sleep", cx);
    repo.run(ReplaceNext, cx);
    let text = repo.text(cx).unwrap();
    assert_eq!(text.matches("sleep").count(), 1);
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
    repo.press("cmd-w", cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
}

#[gpui::test]
fn a_read_only_file_has_no_replace(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("link.ts", None)], cx);
    let outside = repo.root.join("outside.ts");
    fs::write(&outside, THREE_TIMES).unwrap();
    symlink(&outside, repo.file("link.ts")).unwrap();
    repo.click("path-0-0", cx);
    repo.press("cmd-f", cx);
    repo.type_text("wait", cx);
    assert_eq!(repo.matches(cx).as_deref(), Some("1/3"));
    repo.run(Replace, cx);
    assert!(!repo.offers_replace(cx));
    repo.run(ReplaceAll, cx);
    assert_eq!(repo.text(cx).as_deref(), Some(THREE_TIMES));
}

#[gpui::test]
fn the_key_of_text_search_is_free(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.press("cmd-shift-f", cx);
    assert_eq!(repo.matches(cx), None);
    repo.press("cmd-f cmd-shift-f", cx);
    assert!(!repo.offers_replace(cx));

    let searches = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = searches.clone();
    cx.update(|cx| {
        cx.bind_keys([KeyBinding::new("cmd-shift-f", SearchAllFiles, None)]);
        cx.on_action(move |_: &SearchAllFiles, _| counted.set(counted.get() + 1));
    });
    repo.press("cmd-shift-f", cx);
    assert_eq!(searches.get(), 1);
}
