use tako_protocol::language_server::{LineSpan, Signature};

use super::completion::Line;
use super::language_server::typescript;
use super::symbols::QUEUE;
use super::*;

const SIGNATURE: &str = "code-intelligence/150-signature-help";
const AWAIT: u32 = 22;
const WITH_RETRY: &str = "withRetry<T>(fn: () => Promise<T>, tries?: number): Promise<T>";
const FN: &str = "fn: () => Promise<T>";
const TRIES: &str = "tries?: number";
const TRIES_AGAIN: &str = "Tries a call again when it fails. Waits longer each time.";
const OPTIONS: &str = "options: { method?: string, body?: unknown, tries?: number }";
const REQUEST: &str = "request<T>(path: string, options: { method?: string, body?: unknown, tries?: number }): Promise<T>";

impl Preview {
    fn shows(&self, label: &str, parameters: &[&str], active: usize, docs: Option<&str>) {
        let spans = parameters.iter().map(|parameter| {
            let start = label.find(parameter).expect("no such parameter");
            LineSpan {
                start: start as u32,
                end: (start + parameter.len()) as u32,
            }
        });
        self.takod.set_signature(Some(Signature {
            label: label.to_string(),
            parameters: spans.collect(),
            active: (!parameters.is_empty()).then_some(active),
            docs: docs.map(str::to_string),
        }));
    }

    fn type_in_the_queue(&mut self, number: u32, before: &str, typed: &str) {
        let line = Line {
            number,
            before,
            typed,
        };
        self.type_on(QUEUE, &line, &typescript("running"));
    }
}

fn preview(name: &str, steps: impl Fn(&mut Preview)) {
    preview_editor(&format!("150-{name}"), SIGNATURE, WINDOW, steps);
}

fn with_completion(preview: &mut Preview) {
    let line = Line {
        number: AWAIT,
        before: "      await withRetry(() => push",
        typed: "(ba",
    };
    let push = "push(batch: Batch): Promise<void>";
    let docs = Some("Sends one batch to the server.");
    preview.shows(push, &["batch: Batch"], 0, docs);
    let rows = [("batch", "Batch", "", ""), ("batches", "Batch[]", "", "")];
    preview.offers_names(&line, "ba", &rows);
    preview.type_on(QUEUE, &line, &typescript("running"));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn signature_card_screens() {
    let after_the_parenthesis = |preview: &mut Preview| {
        preview.shows(WITH_RETRY, &[FN, TRIES], 0, Some(TRIES_AGAIN));
        preview.type_in_the_queue(AWAIT, "      await withRetry", "(");
    };
    preview("after-a-parenthesis", after_the_parenthesis);
    preview_editor(
        "150-after-a-parenthesis-narrow",
        SIGNATURE,
        NARROW,
        after_the_parenthesis,
    );
    preview("after-the-comma", |preview| {
        preview.shows(WITH_RETRY, &[FN, TRIES], 1, Some(TRIES_AGAIN));
        preview.type_in_the_queue(AWAIT, "      await withRetry(() => push(batch)", ", ");
    });
    preview("long", |preview| {
        preview.shows(REQUEST, &["path: string", OPTIONS], 1, None);
        preview.type_in_the_queue(AWAIT, "      await request('/batches'", ", { ");
    });
    preview("with-completion", with_completion);
    preview("no-parameters", |preview| {
        preview.shows("isFull(): boolean", &[], 0, None);
        preview.type_in_the_queue(15, "    if (this.isFull", "(");
    });
    preview("first-line", |preview| {
        let start = "start(queue: SyncQueue, every: number): void";
        preview.shows(start, &["queue: SyncQueue", "every: number"], 0, None);
        preview.type_in_the_queue(1, "start", "(");
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn signature_reason_screens() {
    preview("no-function-call", |preview| {
        let line = "      await withRetry(() => push(batch), this.options.tries)";
        preview.type_in_the_queue(AWAIT, line, "");
        preview.caret_at(AWAIT, 7);
        preview.ask_with("shift-cmd-space");
    });
    for (name, state) in [("reading", "starting"), ("no-server", "ask")] {
        preview(name, |preview| {
            let line = Line {
                number: AWAIT,
                before: "      await withRetry",
                typed: "(",
            };
            preview.type_on(QUEUE, &line, &typescript(state));
            preview.ask_with("shift-cmd-space");
        });
    }
}
