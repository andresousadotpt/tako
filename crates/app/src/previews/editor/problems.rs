use super::language_server::{Shown, checked_rust, rust, typescript};
use super::symbols::{QUEUE, QUEUE_TEXT, RETRY, RETRY_TEXT, queue_symbols};
use super::*;

const PROBLEMS: &str = "code-intelligence/145-problems-list";
const JOBS: &str = "src/jobs/queue.rs";
const MAIN: &str = "src/main.rs";
const BANNER_TEXT: &str = r#"import { queue } from "../queue"

type Props = { batch: Batch }

export function SyncBanner() {}
"#;
const LONG_MESSAGE: &str = "mismatched types\nexpected struct `Duration`, found `u64`\nexpected enum `Result<Duration, RetryError>`\n   found type `Result<u64, RetryError>`";

struct Found {
    line: u32,
    column: u32,
    length: u32,
    severity: &'static str,
    message: &'static str,
    code: &'static str,
}

impl Found {
    fn error(line: u32, column: u32, message: &'static str, code: &'static str) -> Found {
        Found {
            line,
            column,
            length: 4,
            severity: "error",
            message,
            code,
        }
    }

    fn with(self, severity: &'static str) -> Found {
        Found { severity, ..self }
    }

    fn of_length(self, length: u32) -> Found {
        Found { length, ..self }
    }

    fn as_json(&self) -> Value {
        json!({
            "start": {"line": self.line - 1, "column": self.column - 1},
            "end": {"line": self.line - 1, "column": self.column - 1 + self.length},
            "severity": self.severity,
            "message": self.message,
            "code": self.code,
        })
    }
}

impl Preview {
    fn has_problems(&mut self, (repo, file): (&str, &str), version: Option<i32>, found: &[Found]) {
        let problems: Vec<Value> = found.iter().map(Found::as_json).collect();
        let found = json!({
            "path": self.files.path(repo, file),
            "version": version,
            "problems": problems,
        });
        self.takod
            .notify_app(method::LANGUAGE_SERVER_PROBLEMS, Some(found));
        self.a_second_later();
    }

    fn open_three_files_with_problems(&mut self) {
        let running = typescript("running");
        self.files.write("web", BANNER, BANNER_TEXT.as_bytes());
        let queue = QUEUE_TEXT.replace("options.tries)", "options.retries)");
        self.files.write("sync-service", QUEUE, queue.as_bytes());
        let net = NET_TEXT.replace("await sleep", "await slep");
        self.files.write("sync-service", NET, net.as_bytes());

        self.open_with(QUEUE, 22, &running);
        let queue = "Property 'retries' does not exist on type 'QueueOptions'.";
        let queue = Found::error(22, 55, queue, "2339").of_length(7);
        self.has_problems(("sync-service", QUEUE), Some(1), &[queue]);
        self.open("web", BANNER, 1);
        let banner = "'Props' is declared but never used.";
        let banner = Found::error(3, 6, banner, "6196").of_length(5).with("hint");
        self.has_problems(("web", BANNER), Some(1), &[banner]);
        self.open("sync-service", NET, 12);
        let net = "Cannot find name 'slep'. Did you mean 'sleep'?";
        let net = Found::error(15, 13, net, "2552");
        self.has_problems(("sync-service", NET), Some(1), &[net]);
        self.a_second_later();
    }

    fn open_retry_in_rust(&mut self, shown: &Shown) {
        let text = RETRY_TEXT.as_bytes();
        self.files.write("sync-service", RETRY, text);
        self.open_with(RETRY, 15, shown);
        self.caret_at(15, 9);
    }

    fn finds_problems_in_the_whole_repo(&mut self) {
        let jobs = [
            Found::error(52, 9, "use of moved value: `job`", "E0382"),
            Found::error(
                71,
                9,
                "mismatched types: expected `Duration`, found `u64`",
                "E0308",
            ),
        ];
        self.has_problems(("sync-service", JOBS), None, &jobs);
        let main = [
            Found::error(9, 5, "unused import: `std::fmt`", "unused_imports").with("warning"),
            Found::error(40, 9, "unused variable: `port`", "unused_variables").with("warning"),
        ];
        self.has_problems(("sync-service", MAIN), None, &main);
    }

    fn show_the_problems(&mut self) {
        self.press("shift-cmd-m");
        self.a_second_later();
    }
}

fn preview(name: &str, steps: impl Fn(&mut Preview)) {
    preview_editor(&format!("145-{name}"), PROBLEMS, WINDOW, steps);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn problems_list_screens() {
    let after_f8 = |preview: &mut Preview| {
        preview.open_three_files_with_problems();
        preview.takod.set_symbols(queue_symbols());
        preview.expand();
        preview.show_the_problems();
        preview.press("f8");
        preview.press("f8");
        preview.a_second_later();
    };
    preview("list-after-f8", after_f8);
    preview_editor("145-list-narrow", PROBLEMS, NARROW, |preview| {
        preview.open_three_files_with_problems();
        preview.show_the_problems();
        preview.press("f8");
        preview.a_second_later();
    });
    preview("f8-with-the-list-closed", |preview| {
        preview.open_three_files_with_problems();
        preview.press("f8");
        preview.a_second_later();
    });
    preview("rust-whole-repo", |preview| {
        preview.open_retry_in_rust(&checked_rust());
        preview.finds_problems_in_the_whole_repo();
        preview.show_the_problems();
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn problem_card_screens() {
    let on_line_15 = |preview: &mut Preview, found: Found| {
        preview.open_retry_in_rust(&checked_rust());
        preview.has_problems(("sync-service", RETRY), Some(1), &[found]);
        preview.press("f8");
        preview.a_second_later();
    };
    preview("warning-card", |preview| {
        let warning = Found::error(15, 13, "unused variable: `wait`", "unused_variables");
        on_line_15(preview, warning.with("warning"));
    });
    preview("long-message-card", |preview| {
        on_line_15(preview, Found::error(15, 20, LONG_MESSAGE, "E0308"));
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_problems_screens() {
    preview("none", |preview| {
        preview.open_with(NET, 15, &typescript("running"));
        preview.show_the_problems();
    });
    let in_rust = [
        ("rust-cargo-check-off", rust("running")),
        ("rust-none-in-the-repo", checked_rust()),
        ("reading", rust("starting")),
        ("no-server", rust("ask")),
        ("failed", rust("failed")),
    ];
    for (name, shown) in in_rust {
        preview(name, |preview| {
            preview.open_retry_in_rust(&shown);
            preview.show_the_problems();
        });
    }
}
