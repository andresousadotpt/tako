use tako_protocol::language_server::{Hint, HintKind, TextPlace};

use super::language_server::{Shown, rust, typescript};
use super::symbols::{QUEUE, QUEUE_TEXT, RETRY, RETRY_TEXT, queue_symbols};
use super::*;
use crate::actions::SwitchInlayHints;

const HINTS: &str = "code-intelligence/158-inlay-hints";
const CARET_IN_THE_QUEUE: (u32, u32) = (23, 6);
const CARET_IN_RETRY: (u32, u32) = (17, 6);
const FROM_THE_RIGHT_CLICK_TO_THE_SWITCH: (f32, f32) = (230., 644.);

fn hint(text: &str, before: &str, shown: &str) -> Hint {
    let offset = text.find(before).expect("no such text") + before.len();
    let line_start = text[..offset].rfind('\n').map_or(0, |end| end + 1);
    let kind = if shown.starts_with(':') {
        HintKind::Type
    } else {
        HintKind::ParameterName
    };
    Hint {
        at: TextPlace {
            line: text[..offset].matches('\n').count() as u32,
            column: (offset - line_start) as u32,
        },
        text: shown.to_string(),
        kind,
    }
}

fn hints_in_the_queue() -> Vec<Hint> {
    let hints = [
        ("async flush()", ": Promise<void>"),
        ("const batches", ": Batch[]"),
        ("splice(", "start: "),
        ("for (const batch", ": Batch"),
        ("withRetry(", "fn: "),
        ("=> push(", "batch: "),
        ("push(batch), ", "tries: "),
        ("private isFull()", ": boolean"),
    ];
    let hints = hints.map(|(before, shown)| hint(QUEUE_TEXT, before, shown));
    hints.to_vec()
}

fn hints_in_retry() -> Vec<Hint> {
    let hints = [
        ("let wait", ": Duration"),
        ("pow(", "exp: "),
        ("wait.min(", "other: "),
    ];
    let hints = hints.map(|(before, shown)| hint(RETRY_TEXT, before, shown));
    hints.to_vec()
}

impl Preview {
    fn turn_the_hints_on(&mut self) {
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| {
                editor.run_from_the_palette(&SwitchInlayHints, window, cx);
            });
        });
        self.a_second_later();
    }

    fn open_with_hints(
        &mut self,
        (file, text): (&str, &str),
        (line, column): (u32, u32),
        hints: Vec<Hint>,
        shown: &Shown,
    ) {
        self.files.write("sync-service", file, text.as_bytes());
        self.takod.set_hints(hints);
        self.open_with(file, line, shown);
        self.found_no_problems(file);
        self.caret_at(line, column);
    }

    fn open_the_queue_with_hints(&mut self) {
        self.takod.set_symbols(queue_symbols());
        let hints = hints_in_the_queue();
        let running = typescript("running");
        self.open_with_hints((QUEUE, QUEUE_TEXT), CARET_IN_THE_QUEUE, hints, &running);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn inlay_hint_screens() {
    let preview = |name: &str, steps: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("158-{name}"), HINTS, WINDOW, steps);
    };
    let open_retry = |preview: &mut Preview| {
        let hints = hints_in_retry();
        preview.open_with_hints((RETRY, RETRY_TEXT), CARET_IN_RETRY, hints, &rust("running"));
    };
    preview("off", &Preview::open_the_queue_with_hints);
    preview("on", &|preview| {
        preview.open_the_queue_with_hints();
        preview.turn_the_hints_on();
    });
    preview("rust-off", &open_retry);
    preview("rust-on", &|preview| {
        open_retry(preview);
        preview.turn_the_hints_on();
    });
    let (x, y) = IN_THE_TEXT;
    let (right, down) = FROM_THE_RIGHT_CLICK_TO_THE_SWITCH;
    preview("menu-off", &|preview| {
        preview.open_the_queue_with_hints();
        preview.right_click(x, y);
        preview.point_at(x + right, y + down);
    });
    preview("menu-on", &|preview| {
        preview.open_the_queue_with_hints();
        preview.right_click(x, y);
        preview.click((x + right, y + down));
        preview.a_second_later();
    });
}
