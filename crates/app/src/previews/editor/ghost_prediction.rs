use tako_protocol::RpcError;

use super::*;

const EVERY_STATE: &str = "editor/218-ghost-prediction";
const LINE_ABOVE: u32 = 15;
const YOURS: &str = "await sleep(200 * 2 ** i)";
const THEIRS: &str = "await sleep(backoff(i))";
const TOO_LONG: &str = "await sleep(backoff(i, { jitter: true, most: MAX_DELAY, least: 200, seed: tries, unit: \"ms\", signal: controller.signal, onWait: (delay) => log.debug(`waits ${delay} ms`) }))";
const ASK: &str = method::GHOST_PREDICTION_ASK;

fn from_the_arm(text: &str) -> Value {
    json!({"state": "line", "text": text, "from": {"arm": "Writer"}})
}

impl Preview {
    fn write_a_line(&mut self, text: &str) {
        let without_yours: Vec<&str> = NET_TEXT
            .lines()
            .filter(|line| !line.contains("await sleep"))
            .collect();
        let file = without_yours.join("\n") + "\n";
        self.files.write("sync-service", NET, file.as_bytes());
        self.open("sync-service", NET, LINE_ABOVE);
        self.in_window(|window, _| window.activate_window());
        self.write_under_the_line_above(text);
    }

    fn write_under_the_line_above(&mut self, text: &str) {
        self.press("cmd-right");
        self.press("enter");
        self.write(text);
        self.press("down");
        self.a_second_later();
        self.picture();
    }

    fn fail_to_predict(&self) {
        let reason = "Claude Code didn't answer in 30 seconds";
        self.takod.fail_with(ASK, RpcError::internal(reason));
    }

    fn turn_predictions_off(&mut self) {
        let off = json!({"ghost_prediction": "off"});
        let off = off.as_object().expect("the settings are an object");
        self.takod.set_settings_file(off.clone());
        let changed = json!({"keys": [["ghost_prediction"]]});
        self.takod
            .notify_app(method::SETTINGS_CHANGED, Some(changed));
        self.cx.run_until_parked();
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn ghost_prediction_screens() {
    let preview = |name: &str, answer: Value, yours: &str, then: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("218-{name}"), EVERY_STATE, WINDOW, |preview| {
            preview.takod.set_reply(ASK, answer.clone());
            preview.write_a_line(yours);
            then(preview);
        });
    };
    let as_it_is = |_: &mut Preview| {};
    preview("click", from_the_arm(THEIRS), YOURS, &as_it_is);
    preview("tab", from_the_arm(THEIRS), YOURS, &|preview| {
        preview.press("up");
        preview.press("cmd-right");
    });
    preview("taken", from_the_arm(THEIRS), YOURS, &|preview| {
        preview.press("up");
        preview.press("tab");
    });
    preview("same", from_the_arm(THEIRS), THEIRS, &as_it_is);
    preview("long", from_the_arm(TOO_LONG), YOURS, &as_it_is);
    let agent = json!({"state": "line", "text": THEIRS, "from": {"agent": "Claude Code"}});
    preview("agent", agent, YOURS, &as_it_is);
    let not_here = json!({"state": "not_in_this_file"});
    preview("not-in-this-file", not_here, YOURS, &as_it_is);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_ghost_prediction_screens() {
    let preview = |name: &str, steps: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("218-{name}"), EVERY_STATE, WINDOW, |preview| {
            steps(preview);
        });
    };
    preview("failed", &|preview| {
        preview.fail_to_predict();
        preview.write_a_line(YOURS);
    });
    preview("stopped", &|preview| {
        preview.fail_to_predict();
        preview.write_a_line(YOURS);
        for text in ["one()", "two()"] {
            preview.write_under_the_line_above(text);
        }
    });
    preview("off", &|preview| {
        preview.write_a_line(YOURS);
        preview.turn_predictions_off();
    });
}
