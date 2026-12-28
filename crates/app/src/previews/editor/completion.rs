use tako_protocol::arm::ArmId;
use tako_protocol::blank::BlankState;
use tako_protocol::language_server::{CompletionRow, CompletionRowDocs, TextPlace, TextSpan};
use tako_testkit::sample_task_with_a_blank;

use super::language_server::{Shown, rust, typescript};
use super::symbols::{QUEUE, QUEUE_TEXT, RETRY, RETRY_TEXT, queue_symbols};
use super::*;

const LOW: (f32, f32) = (1_440., 480.);
const COMPLETION: &str = "code-intelligence/149-completion";
const AWAIT: u32 = 22;
const BATCHES: u32 = 20;
const WAIT: u32 = 15;
const WITH_RETRY: u32 = 6;

pub(super) struct Line<'a> {
    pub(super) number: u32,
    pub(super) before: &'a str,
    pub(super) typed: &'a str,
}

impl Preview {
    pub(super) fn type_on(&mut self, file: &str, line: &Line<'_>, shown: &Shown) {
        let text = if file == RETRY {
            RETRY_TEXT
        } else {
            QUEUE_TEXT
        };
        let text = with_line(text, line.number, line.before);
        self.files.write("sync-service", file, text.as_bytes());
        if file == QUEUE {
            self.takod.set_symbols(queue_symbols());
        }
        self.open_text(file, line.number, shown);
        self.caret_at(line.number, line.before.len() as u32 + 1);
        self.picture();
        for letter in line.typed.chars() {
            self.write(&letter.to_string());
            self.a_second_later();
        }
        self.picture();
    }

    pub(super) fn offers_names(
        &self,
        line: &Line<'_>,
        word: &str,
        rows: &[(&str, &str, &str, &str)],
    ) {
        let place = |column: usize| TextPlace {
            line: line.number - 1,
            column: column as u32,
        };
        let end = line.before.len() + line.typed.len();
        let span = TextSpan {
            start: place(end - word.len()),
            end: place(end),
        };
        let some = |text: &str| (!text.is_empty()).then(|| text.to_string());
        let names = rows.iter().map(|(label, detail, _, _)| CompletionRow {
            label: label.to_string(),
            detail: some(detail),
            span,
            text: label.to_string(),
            needs_import: false,
        });
        let docs = rows.iter().map(|(_, _, code, docs)| CompletionRowDocs {
            detail: None,
            code: some(code),
            docs: some(docs),
            import: Vec::new(),
        });
        self.takod.set_completion(names.collect(), docs.collect());
    }

    pub(super) fn ask_with(&mut self, keys: &'static str) {
        self.press(keys);
        self.a_second_later();
    }
}

fn with_line(text: &str, number: u32, line: &str) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    lines[number as usize - 1] = line;
    lines.join("\n") + "\n"
}

fn typed_wi(preview: &mut Preview) {
    let line = Line {
        number: AWAIT,
        before: "      await w",
        typed: "i",
    };
    let rows = [
        (
            "withRetry",
            "<T>(fn, tries?): Promise<T>",
            "function withRetry<T>(\n  fn: () => Promise<T>, tries = 3\n)",
            "Tries a call again when it fails. Waits longer each time.",
        ),
        ("width", "number", "", ""),
        ("window", "Window", "", ""),
    ];
    preview.offers_names(&line, "wi", &rows);
    preview.type_on(QUEUE, &line, &typescript("running"));
}

fn typed_a_dot(preview: &mut Preview) {
    let line = Line {
        number: BATCHES,
        before: "    const batches = this.items.",
        typed: "s",
    };
    let docs = "Takes items out of an array and returns them.";
    let rows = [
        ("slice", "(start?, end?): Batch[]", "", docs),
        ("some", "(test): boolean", "", docs),
        ("sort", "(compare?): Batch[]", "", docs),
        ("splice", "(start, count?): Batch[]", "", docs),
    ];
    preview.offers_names(&line, "s", &rows);
    preview.type_on(QUEUE, &line, &typescript("running"));
    preview.press("up");
    preview.a_second_later();
}

fn typed_near_the_right_edge(preview: &mut Preview) {
    let line = Line {
        number: AWAIT,
        before: "      await withRetry(() => push(batch), this.options.",
        typed: "t",
    };
    let docs = "How often it tries a call.";
    preview.offers_names(&line, "t", &[("tries", "number", "", docs)]);
    preview.type_on(QUEUE, &line, &typescript("running"));
}

const DOCS_WITH_CODE: &str = "Makes a new [`Duration`](https://doc.rust-lang.org/core/time/struct.Duration.html) from the specified number of whole seconds. It **never** panics.

# Examples

```rust
use std::time::Duration;

let duration = Duration::from_secs(5);

assert_eq!(5, duration.as_secs());
```";

fn typed_a_path_with_code_in_the_docs(preview: &mut Preview) {
    let line = Line {
        number: WAIT,
        before: "        let wait = Duration:",
        typed: ":",
    };
    let makes_one = "fn(u64) -> Duration";
    let rows = [
        ("from_secs", makes_one, "", DOCS_WITH_CODE),
        ("from_millis", makes_one, "", DOCS_WITH_CODE),
    ];
    preview.offers_names(&line, "", &rows);
    preview.type_on(RETRY, &line, &rust("running"));
}

fn typed_with_many_names(preview: &mut Preview) {
    let line = Line {
        number: AWAIT,
        before: "      await ",
        typed: "w",
    };
    let names: Vec<String> = (1..=30).map(|number| format!("worker{number}")).collect();
    let long = "Runs a job. ".repeat(40);
    let code = "const worker: Worker<Job, Result<Batch, SyncError>, Options>";
    let rows: Vec<(&str, &str, &str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "Worker", code, long.trim()))
        .collect();
    preview.offers_names(&line, "w", &rows);
    preview.type_on(QUEUE, &line, &typescript("running"));
    preview.press("up");
}

fn typed_in_your_blank(preview: &mut Preview) {
    let mut task = sample_task_with_a_blank(BlankState::Open);
    let blank = task.blank.as_mut().expect("the sample has a blank");
    blank.by.arm = ArmId("writer".to_string());
    blank.path = NET.to_string();
    blank.line = WITH_RETRY;
    blank.name = "withRetry(fn, tries)".to_string();
    let changed = json!({"session": SAMPLE_SESSION, "task": task});
    preview
        .takod
        .notify_app(method::TASK_CHANGED, Some(changed));
    let text = with_line(NET_TEXT, WAIT, "      a");
    preview.files.write("sync-service", NET, text.as_bytes());
    preview.open_with(NET, WAIT, &typescript("running"));
    preview.caret_at(WAIT, 8);
    preview.write("w");
    preview.a_second_later();
}

fn typed_a_path(preview: &mut Preview) {
    let line = Line {
        number: WAIT,
        before: "        let wait = Duration:",
        typed: ":",
    };
    let makes_one = "fn(u64) -> Duration";
    let docs = "Makes a duration from whole seconds.";
    let rows = [
        ("from_secs", makes_one, "", docs),
        ("from_millis", makes_one, "", docs),
        ("from_micros", makes_one, "", docs),
        ("MAX", "Duration", "", docs),
        ("ZERO", "Duration", "", docs),
    ];
    preview.offers_names(&line, "", &rows);
    preview.type_on(RETRY, &line, &rust("running"));
}

fn typed_zq(preview: &mut Preview, shown: &Shown) {
    let line = Line {
        number: AWAIT,
        before: "      await z",
        typed: "q",
    };
    preview.type_on(QUEUE, &line, shown);
    preview.ask_with("ctrl-space");
}

fn typed_du(preview: &mut Preview, shown: &Shown) {
    let line = Line {
        number: WAIT,
        before: "        let wait = D",
        typed: "u",
    };
    preview.type_on(RETRY, &line, shown);
    preview.ask_with("ctrl-space");
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn completion_list_screens() {
    preview_editor("149-as-you-type", COMPLETION, WINDOW, |preview| {
        typed_wi(preview);
        preview.expand();
        preview.a_second_later();
        preview.ask_with("ctrl-space");
    });
    preview_editor("149-after-a-dot-narrow", COMPLETION, NARROW, typed_a_dot);
    preview_editor(
        "149-near-the-right-edge",
        COMPLETION,
        WINDOW,
        typed_near_the_right_edge,
    );
    preview_editor("149-your-blank", COMPLETION, WINDOW, typed_in_your_blank);
    preview_editor("149-rust-after-a-path", COMPLETION, WINDOW, typed_a_path);
    preview_editor("149-docs-with-code", COMPLETION, WINDOW, |preview| {
        typed_a_path_with_code_in_the_docs(preview);
        preview.expand();
        preview.a_second_later();
    });
    preview_editor(
        "149-docs-with-code-narrow",
        COMPLETION,
        WINDOW,
        typed_a_path_with_code_in_the_docs,
    );
    preview_editor("149-many-names", COMPLETION, WINDOW, |preview| {
        typed_with_many_names(preview);
        preview.expand();
        preview.point_at(520., 690.);
        preview.a_second_later();
    });
    preview_editor("149-above-the-line", COMPLETION, LOW, |preview| {
        typed_wi(preview);
        preview.expand();
        preview.a_second_later();
    });
    preview_editor("149-above-the-line-narrow", COMPLETION, LOW, typed_a_dot);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn completion_reason_screens() {
    preview_editor("149-no-names", COMPLETION, WINDOW, |preview| {
        typed_zq(preview, &typescript("running"));
    });
    for (name, state) in [("reading", "starting"), ("no-server", "ask")] {
        preview_editor(&format!("149-{name}"), COMPLETION, WINDOW, |preview| {
            typed_du(preview, &rust(state));
        });
    }
    preview_editor("149-no-answer", COMPLETION, WINDOW, |preview| {
        preview.takod.time_out_on(method::LANGUAGE_SERVER_COMPLETE);
        typed_du(preview, &rust("running"));
    });
}
