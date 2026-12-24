use tako_protocol::language_server::SpanEdit;

use super::*;

const WITH_SLEEP: &str = "import { sleep, wait } from \"./time\"\n\nawait sleep(200)\nwait";

fn wait_from_time(typed: u32) -> (CompletionRow, CompletionRowDocs) {
    let after_sleep = TextPlace {
        line: 0,
        column: 14,
    };
    let import = SpanEdit {
        span: TextSpan {
            start: after_sleep,
            end: after_sleep,
        },
        text: ", wait".to_string(),
    };
    let row = CompletionRow {
        needs_import: true,
        ..row("wait", Some("./time"), typed)
    };
    let docs = CompletionRowDocs {
        import: vec![import],
        ..docs("number")
    };
    (row, docs)
}

impl Repo {
    fn offers_a_name_to_import(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::at_the_end_of("typescript", "running", cx);
        repo.offers_wait(1);
        repo
    }

    fn offers_wait(&self, typed: u32) {
        let (row, docs) = wait_from_time(typed);
        self.harness.takod.set_completion(vec![row], vec![docs]);
    }

    fn opens_the_list_before_its_docs(&self, cx: &mut TestAppContext) {
        self.harness.takod.time_out_on(DOCS);
        self.type_and_wait("w", cx);
        self.harness.takod.answer_again(DOCS);
        self.offers_wait(2);
        self.press_at_once(&["a"], cx);
        while self.sent(DOCS).len() < 2 {
            assert!(cx.executor().tick() || cx.dispatcher.advance_clock_to_next_timer());
        }
    }
}

#[gpui::test]
fn a_name_you_take_brings_its_import(cx: &mut TestAppContext) {
    let repo = Repo::offers_a_name_to_import(cx);
    repo.type_and_wait("w", cx);
    assert_eq!(repo.list_of_names(cx).unwrap(), ["wait ./time"]);
    repo.press_and_wait("tab", cx);
    assert_eq!(repo.text(cx).unwrap(), WITH_SLEEP);
    assert_eq!(repo.list_of_names(cx), None);
    repo.type_text("!", cx);
    assert!(repo.text(cx).unwrap().ends_with("\nwait!"));
    repo.press("cmd-z", cx);
    repo.press("cmd-z", cx);
    assert_eq!(repo.text(cx).unwrap(), format!("{NET_TEXT}w"));
}

#[gpui::test]
fn an_import_that_comes_late_joins_the_name(cx: &mut TestAppContext) {
    let repo = Repo::offers_a_name_to_import(cx);
    repo.opens_the_list_before_its_docs(cx);
    repo.press_at_once(&["tab"], cx);
    assert_eq!(repo.text(cx).unwrap(), format!("{NET_TEXT}wait"));
    repo.press_at_once(&["+", "1"], cx);
    repo.wait_for_the_answers(cx);
    assert_eq!(repo.text(cx).unwrap(), format!("{WITH_SLEEP}+1"));
    repo.type_text("0", cx);
    assert!(repo.text(cx).unwrap().ends_with("\nwait+10"));
}

#[gpui::test]
fn a_late_import_leaves_a_text_you_changed_alone(cx: &mut TestAppContext) {
    let repo = Repo::offers_a_name_to_import(cx);
    repo.opens_the_list_before_its_docs(cx);
    repo.press_at_once(&["tab", "cmd-z"], cx);
    repo.wait_for_the_answers(cx);
    assert_eq!(repo.text(cx).unwrap(), format!("{NET_TEXT}wa"));
}
