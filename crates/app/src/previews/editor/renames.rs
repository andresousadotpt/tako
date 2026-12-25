use tako_protocol::RpcError;
use tako_protocol::language_server::{
    CantEditReason, EditBase, EditSet, FileEdits, Fix, FixId, FixKind, SpanEdit, TextPlace,
    TextSpan,
};
use tako_testkit::{places_of, rename_in};

use super::language_server::{rust, typescript};
use super::symbols::{RETRY, RETRY_TEXT};
use super::*;

const RENAME: &str = "code-intelligence/152-rename";
const PREVIEW: &str = "code-intelligence/153-edit-preview";
const STATES: &str = "code-intelligence/154-edit-preview-states";
const PREVIEW_NARROW: &str = "code-intelligence/155-edit-preview-narrow";
const REFACTORINGS: &str = "code-intelligence/156-refactorings";
const MENU: &str = "code-intelligence/142-menu-with-every-action";
const TIME_TEXT: &str = "// Waits, then goes on.\nexport function sleep(ms: number): Promise<void> {\n  return new Promise((done) => setTimeout(done, ms))\n}\n";
const POLL: &str = "lib/poll.ts";
const POLL_START: &str = r#"import { sleep } from "./time"
import { check } from "./check"

export interface PollOptions {
  interval: number
}

export const DEFAULTS: PollOptions = {
  interval: 1_000,
}

export function fast(): PollOptions {
  return { interval: 100 }
}

export function slow(): PollOptions {
  return { interval: 10_000 }
}

export async function poll({ interval }: PollOptions, done = false) {
  while (!done) {
    await sleep(interval)
    done = await check()
  }
}
"#;
const MAIN: &str = "src/main.rs";
const CALL: (u32, u32) = (15, 13);
const SHOW_IT_WHEN_ITS_DONE: (f32, f32) = (1_350., 112.);

fn hash_of(text: &str) -> EditBase {
    EditBase::Hash(blake3::hash(text.as_bytes()).to_hex().to_string())
}

pub(super) fn whole_net() -> String {
    NET_TEXT.replace("MAX_DELAY)\n    }", "MAX_DELAY))\n    }")
}

fn main_text() -> String {
    let start = "use std::env;\nmod jobs;\nmod retry;\n\nfn main() {\n";
    let steps = (1..=19).map(|step| format!("    jobs::run({step});\n"));
    let steps: String = steps.collect();
    format!(
        "{start}{steps}    let wait = retry::Exponential {{ base }};\n    jobs::wait(wait);\n}}\n"
    )
}

impl Preview {
    fn writer_is_in_its_turn(&mut self, in_turn: bool) {
        let session = self.files.session(in_turn);
        self.takod
            .notify_app(method::SESSION_CHANGED, Some(session));
        self.cx.run_until_parked();
    }

    fn open_net_at_the_call(&mut self) {
        self.files.write("sync-service", TIME, TIME_TEXT.as_bytes());
        self.files
            .write("sync-service", POLL, POLL_START.as_bytes());
        self.writer_is_in_its_turn(false);
        self.open_at((NET, &whole_net()), CALL, &typescript("running"));
        let name = places_of("sleep", &whole_net())[1];
        self.takod.set_name_to_rename(name);
    }

    fn version_in_takod(&self, file: &str) -> i32 {
        let path = json!(self.files.path("sync-service", file));
        let sent = [method::LANGUAGE_SERVER_OPEN, method::LANGUAGE_SERVER_EDIT];
        let sent = sent.iter().flat_map(|method| self.takod.sent(method));
        let versions = sent.filter(|sent| sent["path"] == path);
        let versions = versions.filter_map(|sent| sent["version"].as_i64());
        versions.max().expect("the file isn't open") as i32
    }

    fn rename_in_net(&self, text: &str) -> FileEdits {
        let base = EditBase::Version(self.version_in_takod(NET));
        let path = self.files.path("sync-service", NET);
        rename_in(path, base, ["sleep", "pause"], text)
    }

    fn rename_on_disk(&self, file: &str, names: [&str; 2]) -> FileEdits {
        let path = self.files.path("sync-service", file);
        let text = fs::read_to_string(&path).expect("no such sample file");
        rename_in(path, hash_of(&text), names, &text)
    }

    fn answers_with(&self, files: Vec<FileEdits>) {
        let set = EditSet {
            files,
            new_name: None,
        };
        self.takod.set_edit_set(Some(set));
    }

    fn renames_sleep_in_three_files(&self, net: &str) {
        self.answers_with(vec![
            self.rename_on_disk(TIME, ["sleep", "pause"]),
            self.rename_in_net(net),
            self.rename_on_disk(POLL, ["sleep", "pause"]),
        ]);
    }

    fn open_the_rename_field(&mut self) {
        self.press("f2");
        self.a_second_later();
    }

    fn rename_to(&mut self, name: &str) {
        self.open_the_rename_field();
        self.write(name);
        self.press("enter");
        self.a_second_later();
    }

    fn preview_a_rename(&mut self) {
        self.open_net_at_the_call();
        self.renames_sleep_in_three_files(&whole_net());
        self.rename_to("pause");
    }

    fn preview_a_rename_of_unsaved_text(&mut self) {
        self.open_net_at_the_call();
        let yours = whole_net().replace("await sleep", "await  sleep");
        self.files.write("sync-service", NET, yours.as_bytes());
        self.a_second_later();
        self.caret_at(CALL.0, CALL.1);
        self.press("backspace");
        self.a_second_later();
        self.renames_sleep_in_three_files(&whole_net());
        self.rename_to("pause");
    }

    fn refuses_a_rename(&self, asked: &'static str, message: &str) {
        let path = self.files.path("sync-service", NET);
        let error = RpcError::cant_make_edit(CantEditReason::Refused, &path, message);
        self.takod.fail_with(asked, error);
    }

    fn finds_changes(&self, found: &[(FixKind, &str)]) {
        let fixes = found.iter().zip(1..).map(|((kind, title), id)| Fix {
            id: FixId(id),
            title: title.to_string(),
            kind: *kind,
        });
        self.takod.set_fixes(fixes.collect());
    }

    fn select_from(&mut self, columns: u32) {
        for _ in 0..columns {
            self.press("shift-left");
        }
        self.a_second_later();
    }
}

fn rename_screen(name: &str, steps: impl Fn(&mut Preview)) {
    preview_editor(&format!("152-{name}"), RENAME, WINDOW, steps);
}

fn state(name: &str, steps: impl Fn(&mut Preview)) {
    preview_editor(&format!("154-{name}"), STATES, WINDOW, steps);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn rename_screens() {
    rename_screen("field", |preview| {
        preview.open_net_at_the_call();
        preview.open_the_rename_field();
    });
    rename_screen("typed", |preview| {
        preview.open_net_at_the_call();
        preview.open_the_rename_field();
        preview.write("pause");
    });
    rename_screen("finding", |preview| {
        preview.open_net_at_the_call();
        preview.open_the_rename_field();
        preview.write("pause");
        preview.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.say_that_it_finds_uses(cx));
        });
    });
    rename_screen("bad-name", |preview| {
        preview.open_net_at_the_call();
        let says = "“function” is a word of the language.";
        preview.refuses_a_rename(method::LANGUAGE_SERVER_MAKE_EDITS, says);
        preview.rename_to("function");
    });
    rename_screen("outside", |preview| {
        preview.open_net_at_the_call();
        let says = "This rename also changes 2 files outside this worktree. tako can't do that.";
        preview.refuses_a_rename(method::LANGUAGE_SERVER_MAKE_EDITS, says);
        preview.rename_to("pause");
    });
    rename_screen("cant-rename", |preview| {
        preview.open_net_at_the_call();
        let says = "You cannot rename this element.";
        preview.refuses_a_rename(method::LANGUAGE_SERVER_CAN_RENAME, says);
        preview.open_the_rename_field();
    });
    rename_screen("renamed", |preview| {
        preview.open_net_at_the_call();
        preview.answers_with(vec![preview.rename_in_net(&whole_net())]);
        preview.open_the_rename_field();
        preview.write("pause");
        preview.press("enter");
        preview.cx.run_until_parked();
    });
    preview_editor("152-narrow", RENAME, NARROW, |preview| {
        preview.open_net_at_the_call();
        preview.open_the_rename_field();
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn edit_preview_screens() {
    let unsaved = Preview::preview_a_rename_of_unsaved_text;
    preview_editor("153-edit-preview", PREVIEW, WINDOW, unsaved);
    preview_editor("155-narrow", PREVIEW_NARROW, NARROW, unsaved);
    state("arm-at-work", |preview| {
        preview.preview_a_rename();
        preview.writer_is_in_its_turn(true);
    });
    state("waiting", |preview| {
        preview.preview_a_rename();
        preview.writer_is_in_its_turn(true);
        preview.click(SHOW_IT_WHEN_ITS_DONE);
    });
    state("look-again", |preview| {
        preview.open_net_at_the_call();
        preview.renames_sleep_in_three_files(&whole_net());
        preview.rename_to("pause");
        let theirs = format!("{TIME_TEXT}\n");
        preview.files.write("sync-service", TIME, theirs.as_bytes());
        preview.renames_sleep_in_three_files(&whole_net());
        preview.press("cmd-enter");
        preview.a_second_later();
    });
    state("cant-save", |preview| {
        preview.preview_a_rename();
        let poll = preview.files.path("sync-service", POLL);
        fs::set_permissions(poll, Permissions::from_mode(0o444)).expect("can't lock a file");
        preview.press("cmd-enter");
    });
    state("making", |preview| {
        preview.preview_a_rename();
        preview.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.show_that_it_makes_the_set(cx));
        });
    });
    state("applied", |preview| {
        preview.preview_a_rename();
        preview.press("cmd-enter");
    });
    state("cant-undo", |preview| {
        preview.preview_a_rename();
        preview.press("cmd-enter");
        preview.files.write("sync-service", POLL, b"changed\n");
        preview.press("cmd-z");
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn edit_preview_file_screens() {
    let open_main = |preview: &mut Preview| {
        preview.writer_is_in_its_turn(false);
        let retry = RETRY_TEXT.as_bytes();
        preview.files.write("sync-service", RETRY, retry);
        preview.open_at((MAIN, &main_text()), (3, 4), &rust("running"));
    };
    state("renamed-file", |preview| {
        open_main(preview);
        let name = places_of("retry", &main_text())[0];
        preview.takod.set_name_to_rename(name);
        let mut moved = preview.rename_on_disk(RETRY, ["retry", "backoff"]);
        moved.rename_from = Some(moved.path.clone());
        moved.path = preview.files.path("sync-service", "src/backoff.rs");
        let base = EditBase::Version(preview.version_in_takod(MAIN));
        let main = preview.files.path("sync-service", MAIN);
        let main = rename_in(main, base, ["retry", "backoff"], &main_text());
        preview.answers_with(vec![moved, main]);
        preview.rename_to("backoff");
    });
    let extract_a_module = |preview: &mut Preview| {
        preview.writer_is_in_its_turn(false);
        let module = "mod time {\n    pub fn wait(ms: u64) {\n        std::thread::sleep(Duration::from_millis(ms));\n    }\n}\n";
        let text = format!("use std::time::Duration;\nmod jobs;\n{module}\nfn main() {{}}\n");
        preview.open_at((MAIN, &text), (3, 4), &rust("running"));
        preview.finds_changes(&[(FixKind::Refactoring, "Extract module to file")]);
        let place = |line, column| TextPlace { line, column };
        let edit = |start, end, text: &str| SpanEdit {
            span: TextSpan { start, end },
            text: text.to_string(),
        };
        let new_text =
            "pub fn wait(ms: u64) {\n    std::thread::sleep(Duration::from_millis(ms));\n}\n";
        let new = FileEdits {
            path: preview.files.path("sync-service", "src/time.rs"),
            base: EditBase::Create,
            rename_from: None,
            edits: vec![edit(place(0, 0), place(0, 0), new_text)],
        };
        let main = FileEdits {
            path: preview.files.path("sync-service", MAIN),
            base: EditBase::Version(preview.version_in_takod(MAIN)),
            rename_from: None,
            edits: vec![edit(place(2, 8), place(6, 1), ";")],
        };
        preview.answers_with(vec![new, main]);
        preview.press("cmd-.");
        preview.a_second_later();
        preview.press("enter");
        preview.a_second_later();
    };
    state("new-file", extract_a_module);
    state("refactored", |preview| {
        extract_a_module(preview);
        preview.press("cmd-enter");
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn refactoring_screens() {
    let refactorings = |name: &str, steps: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("156-{name}"), REFACTORINGS, WINDOW, steps);
    };
    let extract = [
        (FixKind::Refactoring, "Extract into variable"),
        (FixKind::Refactoring, "Extract into function"),
    ];
    refactorings("selected", &|preview| {
        preview.open_at((RETRY, RETRY_TEXT), (15, 49), &rust("running"));
        preview.select_from(17);
        preview.finds_changes(&extract);
        preview.press("cmd-.");
        preview.a_second_later();
    });
    refactorings("both", &|preview| {
        let text = RETRY_TEXT.replace("pow(attempt);", "pow(attempt)");
        preview.open_at((RETRY, &text), (15, 13), &rust("running"));
        preview.finds_changes(&[
            (FixKind::QuickFix, "Insert “;”"),
            (FixKind::Refactoring, "Inline variable"),
            (FixKind::Refactoring, "Insert explicit type `Duration`"),
        ]);
        preview.press("cmd-.");
        preview.a_second_later();
        preview.press("down");
    });
    refactorings("extracted", &|preview| {
        preview.open_at((RETRY, RETRY_TEXT), (15, 49), &rust("running"));
        preview.select_from(17);
        preview.finds_changes(&extract);
        let place = |line, column| TextPlace { line, column };
        let edit = |start, end, text: &str| SpanEdit {
            span: TextSpan { start, end },
            text: text.to_string(),
        };
        let line = "        let var_name = 2u32.pow(attempt);\n";
        let set = EditSet {
            files: vec![FileEdits {
                path: preview.files.path("sync-service", RETRY),
                base: EditBase::Version(preview.version_in_takod(RETRY)),
                rename_from: None,
                edits: vec![
                    edit(place(14, 0), place(14, 0), line),
                    edit(place(14, 31), place(14, 48), "var_name"),
                ],
            }],
            new_name: Some(TextSpan {
                start: place(14, 12),
                end: place(14, 20),
            }),
        };
        preview.takod.set_edit_set(Some(set));
        preview.press("cmd-.");
        preview.a_second_later();
        preview.press("enter");
        preview.cx.run_until_parked();
    });
    refactorings("typescript", &|preview| {
        preview.open_net_at_the_call();
        preview.caret_at(CALL.0, 52);
        preview.select_from(33);
        preview.finds_changes(&[]);
        preview.press("cmd-.");
        preview.a_second_later();
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn menu_with_rename_screens() {
    let (x, y) = IN_THE_TEXT;
    preview_editor("142-menu-with-rename", MENU, WINDOW, |preview| {
        preview.open_net_at_the_call();
        preview.right_click(x, y);
    });
}
