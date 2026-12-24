use tako_protocol::RpcError;
use tako_protocol::language_server::{
    CantEditReason, Fix, FixId, FixKind, SpanEdit, TextPlace, TextSpan,
};

use super::language_server::{Shown, rust, typescript};
use super::symbols::{QUEUE, QUEUE_TEXT, RETRY, RETRY_TEXT, queue_symbols};
use super::*;

const FIXES: &str = "code-intelligence/151-quick-fixes-and-format";
const NO_FORMAT: &str = "code-intelligence/160-menu-without-format";
const LOW: (f32, f32) = (1_440., 420.);
const BATCHES: (u32, u32) = (20, 11);
const SPELLING: [&str; 2] = [
    "Change spelling to 'sleep'",
    "Add missing function declaration 'slep'",
];
const PRETTIER: &str = ".prettierrc";

fn insert(line: u32, text: &str) -> SpanEdit {
    let place = TextPlace {
        line: line - 1,
        column: 0,
    };
    SpanEdit {
        span: TextSpan {
            start: place,
            end: place,
        },
        text: text.to_string(),
    }
}

fn remove_the_first_letter(line: u32) -> SpanEdit {
    let mut edit = insert(line, "");
    edit.span.end.column = 1;
    edit
}

impl Preview {
    pub(super) fn open_at(
        &mut self,
        (file, text): (&str, &str),
        (line, column): (u32, u32),
        shown: &Shown,
    ) {
        self.files.write("sync-service", file, text.as_bytes());
        if file == QUEUE {
            self.takod.set_symbols(queue_symbols());
        }
        self.open_text(file, line, shown);
        self.caret_at(line, column);
    }

    fn open_the_queue(&mut self) {
        self.open_at((QUEUE, QUEUE_TEXT), BATCHES, &typescript("running"));
    }

    fn ask_for_fixes(&mut self, titles: &[&str]) {
        let fixes = titles.iter().zip(1..).map(|(title, id)| Fix {
            id: FixId(id),
            title: title.to_string(),
            kind: FixKind::QuickFix,
        });
        self.takod.set_fixes(fixes.collect());
        self.press("cmd-.");
        self.a_second_later();
    }

    fn a_name_is_misspelled(&mut self) {
        let text = NET_TEXT.replace("await sleep", "await slep");
        self.open_at((NET, &text), (15, 13), &typescript("running"));
        self.ask_for_fixes(&SPELLING);
    }

    fn uses_prettier(&mut self) {
        self.files.write("sync-service", ".git/HEAD", b"");
        self.files.write("sync-service", PRETTIER, b"{}");
    }

    fn format(&mut self) {
        self.press("shift-alt-f");
        self.cx.run_until_parked();
    }

    fn organize_the_imports(&mut self) {
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.organize_the_imports(window, cx));
        });
    }

    fn finds_fixes_for_a_long_time(&mut self) {
        self.write("1");
        self.write("2");
        self.press("cmd-.");
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.say_that_it_finds_fixes(cx));
        });
    }

    fn refuses_edits(&self, reason: CantEditReason, message: &str) {
        let path = self.files.path("sync-service", QUEUE);
        let error = RpcError::cant_make_edit(reason, &path, message);
        self.takod
            .fail_with(method::LANGUAGE_SERVER_MAKE_EDITS, error);
    }
}

fn fixes(name: &str, steps: impl Fn(&mut Preview)) {
    preview_editor(&format!("151-{name}"), FIXES, WINDOW, steps);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn quick_fix_screens() {
    fixes("spelling", Preview::a_name_is_misspelled);
    preview_editor("151-spelling-narrow", FIXES, NARROW, |preview| {
        preview.a_name_is_misspelled();
        preview.press("down");
    });
    preview_editor("151-spelling-above", FIXES, LOW, |preview| {
        preview.a_name_is_misspelled();
        preview.expand();
        preview.a_second_later();
    });
    fixes("rust", |preview| {
        let text = format!("use std::fmt;\n{RETRY_TEXT}");
        preview.open_at((RETRY, &text), (1, 5), &rust("running"));
        preview.ask_for_fixes(&["Remove unused import", "Remove all unused imports"]);
    });
    fixes("many", |preview| {
        preview.open_the_queue();
        let titles: Vec<String> = (1..=20)
            .map(|number| format!("Add import from \"./a/long/folder/with/a/batch-{number}\""))
            .collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        preview.ask_for_fixes(&titles);
        preview.press("up");
    });
    fixes("cant-apply", |preview| {
        preview.open_the_queue();
        preview.refuses_edits(CantEditReason::Changed, "The file changed.");
        preview.ask_for_fixes(&["Remove unused declaration"]);
        preview.press("enter");
    });
    fixes("nothing-to-fix", |preview| {
        preview.open_the_queue();
        preview.ask_for_fixes(&[]);
    });
    fixes("finding", |preview| {
        preview.open_the_queue();
        preview.finds_fixes_for_a_long_time();
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn format_screens() {
    let one_space_too_many = [21, 22, 23, 24];
    fixes("formatted", |preview| {
        let lines = (1..).zip(QUEUE_TEXT.lines());
        let text: String = lines
            .map(|(number, line)| {
                let space = if one_space_too_many.contains(&number) {
                    " "
                } else {
                    ""
                };
                format!("{space}{line}\n")
            })
            .collect();
        preview.open_at((QUEUE, &text), BATCHES, &typescript("running"));
        let edits = one_space_too_many.map(remove_the_first_letter);
        preview.takod.set_made_edits(edits.to_vec());
        preview.format();
    });
    fixes("already-formatted", |preview| {
        preview.open_the_queue();
        preview.format();
    });
    fixes("organized-imports", |preview| {
        preview.open_the_queue();
        preview.takod.set_made_edits(vec![insert(3, "\n")]);
        preview.organize_the_imports();
    });
    let cant_format = |preview: &mut Preview| {
        let text = RETRY_TEXT.replace("pow(attempt);", "pow(attempt)");
        preview.open_at((RETRY, &text), (15, 49), &rust("running"));
        preview.refuses_edits(CantEditReason::Refused, "expected “;” on line 15");
        preview.format();
    };
    fixes("cant-format", cant_format);
    preview_editor("151-cant-format-narrow", FIXES, NARROW, cant_format);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn format_with_prettier_screens() {
    let (x, y) = IN_THE_TEXT;
    preview_editor("160-menu", NO_FORMAT, WINDOW, |preview| {
        preview.uses_prettier();
        preview.open_the_queue();
        preview.right_click(x, y);
    });
    preview_editor("160-menu-in-rust", NO_FORMAT, WINDOW, |preview| {
        preview.uses_prettier();
        preview.open_at((RETRY, RETRY_TEXT), (14, 8), &rust("running"));
        preview.right_click(x, y);
    });
    for (name, window) in [("160-format", WINDOW), ("160-format-narrow", NARROW)] {
        preview_editor(name, NO_FORMAT, window, |preview| {
            preview.uses_prettier();
            preview.open_the_queue();
            preview.format();
        });
    }
    preview_editor("160-palette", NO_FORMAT, WINDOW, |preview| {
        preview.uses_prettier();
        preview.open_the_queue();
        preview.update(|workspace, window, cx| {
            workspace.toggle_palette(window, cx);
            let palette = workspace.palette().expect("no palette is open").clone();
            palette.update(cx, |palette, cx| palette.type_text("format", window, cx));
        });
    });
}
