use tako_protocol::language_server::{CallDirection, CallId, FunctionCall, TextPlace, TextSpan};

use super::language_server::{Shown, rust, typescript};
use super::symbols::{QUEUE, QUEUE_TEXT, RETRY, RETRY_TEXT, queue_symbols};
use super::*;
use crate::actions::ShowCalls;

const CALLS: &str = "code-intelligence/157-calls";
const START_SYNC: CallId = CallId(1);
const SAVE_NOW: CallId = CallId(2);
const MAIN: CallId = CallId(3);
const RECONNECT: CallId = CallId(4);
const WITH_RETRY: CallId = CallId(5);
const PUSH: CallId = CallId(6);
const SPLICE: CallId = CallId(7);
const ON_FLUSH: (u32, u32) = (19, 10);
const ON_TRIES: (u32, u32) = (5, 3);
const ON_DELAY: (u32, u32) = (14, 8);

fn call(id: CallId, name: &str, path: PathBuf, line: u32) -> FunctionCall {
    let at = TextPlace {
        line: line - 1,
        column: 0,
    };
    FunctionCall {
        id,
        name: name.to_string(),
        path,
        at: TextSpan { start: at, end: at },
    }
}

impl Preview {
    fn in_the_repo(&self, id: CallId, name: &str, file: &str, line: u32) -> FunctionCall {
        self.files.write("sync-service", file, b"export {}\n");
        call(id, name, self.files.path("sync-service", file), line)
    }

    fn knows_the_calls_of_flush(&self) {
        let first = vec![
            self.in_the_repo(START_SYNC, "startSync", "src/sync/start.ts", 12),
            self.in_the_repo(SAVE_NOW, "saveNow", "src/sync/save.ts", 19),
        ];
        let deeper = vec![
            self.in_the_repo(MAIN, "main", "src/main.ts", 8),
            self.in_the_repo(RECONNECT, "onReconnect", "src/net/online.ts", 31),
        ];
        let library = self.files.path("outside", "typescript/lib/lib.es5.d.ts");
        let callees = vec![
            self.in_the_repo(WITH_RETRY, "withRetry", "lib/net.ts", 6),
            self.in_the_repo(PUSH, "push", "src/sync/client.ts", 28),
            call(SPLICE, "splice", library, 1301),
        ];
        let takod = &self.takod;
        takod.set_calls(None, CallDirection::Callers, first);
        takod.set_calls(Some(START_SYNC), CallDirection::Callers, deeper);
        takod.set_calls(None, CallDirection::Callees, callees);
    }

    fn open_queue_with_calls(&mut self) {
        self.files
            .write("sync-service", QUEUE, QUEUE_TEXT.as_bytes());
        self.takod.set_symbols(queue_symbols());
        self.show_calls_at(QUEUE, ON_FLUSH, &typescript("running"));
    }

    fn show_calls_at(&mut self, file: &str, (line, column): (u32, u32), shown: &Shown) {
        self.open_with(file, line, shown);
        self.found_no_problems(file);
        self.caret_at(line, column);
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| {
                editor.run_from_the_palette(&ShowCalls, window, cx);
            });
        });
        self.a_second_later();
    }

    fn make_a_level_wait(&mut self) {
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.make_a_level_wait(cx));
        });
    }

    pub(super) fn found_no_problems(&mut self, file: &str) {
        self.found_problems(file, json!([]));
    }

    fn show_the_callees(&mut self) {
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.show_the_callees(window, cx));
        });
        self.a_second_later();
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn calls_screens() {
    let preview = |name: &str, steps: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("157-{name}"), CALLS, WINDOW, steps);
    };
    preview("callers", &|preview| {
        preview.knows_the_calls_of_flush();
        preview.open_queue_with_calls();
        preview.press("right");
        preview.a_second_later();
    });
    preview("callees", &|preview| {
        preview.knows_the_calls_of_flush();
        preview.open_queue_with_calls();
        preview.show_the_callees();
    });
    preview("a-level-loads", &|preview| {
        preview.knows_the_calls_of_flush();
        preview.open_queue_with_calls();
        preview.make_a_level_wait();
    });
    preview("no-callers", &|preview| {
        let takod = &preview.takod;
        takod.set_calls(None, CallDirection::Callers, Vec::new());
        preview.open_queue_with_calls();
    });
    preview("the-server-reads-the-repo", &|preview| {
        let starting = rust("starting");
        preview.cant_answer(method::LANGUAGE_SERVER_CALLS, &starting);
        preview
            .files
            .write("sync-service", RETRY, RETRY_TEXT.as_bytes());
        preview.show_calls_at(RETRY, ON_DELAY, &starting);
    });
    preview("no-function", &|preview| {
        preview
            .files
            .write("sync-service", QUEUE, QUEUE_TEXT.as_bytes());
        preview.takod.set_symbols(queue_symbols());
        preview.show_calls_at(QUEUE, ON_TRIES, &typescript("running"));
    });
}
