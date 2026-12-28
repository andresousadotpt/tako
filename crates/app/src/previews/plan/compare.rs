use jiff::{ToSpan, ZonedDateTime};
use tako_protocol::task::{Compare, Confidence, GuessPart, ResultPart};

use super::*;

const YOUR_GUESS_IS_HERE: &str = "The Writer is done. Here is your guess next to what it did.";
const NO_GUESS_IS_HERE: &str = "The Writer is done. Here is what it did, and why.";
const STATES: &str = "176-compare-states";
const NOT_CHECKED: &str = "242-not-checked";
const LINE_GONE: &str = "180-pin-line-gone";

fn compared(change: impl FnOnce(&mut Compare)) -> Scene {
    let mut task = task("compare-open", |_| {});
    let compare = &mut task.compares[0];
    let in_two_days = ZonedDateTime::now().date().saturating_add(2.days());
    compare.practice_due = Some(in_two_days.to_string());
    change(compare);
    Scene {
        arms: json!([
            sample_arm("reader", "claude-code", false),
            sample_arm("writer-1", "codex", false),
            sample_arm("tester", "claude-code", false),
        ]),
        said: Some(YOUR_GUESS_IS_HERE),
        ..Scene::of(task)
    }
}

fn guess(parts: &[(&str, bool)]) -> Vec<GuessPart> {
    let part = |(text, right): &(&str, bool)| GuessPart {
        text: text.to_string(),
        right: *right,
    };
    parts.iter().map(part).collect()
}

fn result(parts: &[(&str, bool)]) -> Vec<ResultPart> {
    let part = |(text, surprise): &(&str, bool)| ResultPart {
        text: text.to_string(),
        surprise: *surprise,
    };
    parts.iter().map(part).collect()
}

fn several_files(compare: &mut Compare) {
    compare.why = "The server must save each write once. So the Writer made a key for each batch, and the route checks it.".to_string();
    compare.follow_up = Some("Why a new file?".to_string());
    compare.guess = guess(&[
        ("src/sync/client.ts", true),
        ("src/components/SyncBanner.tsx", true),
        ("src/lib/net.ts", false),
    ]);
    compare.result = result(&[
        ("src/sync/client.ts", false),
        ("src/components/SyncBanner.tsx", false),
        ("src/sync/key.ts", true),
        ("routes/sync.ts", true),
    ]);
}

fn eight_files(compare: &mut Compare) {
    several_files(compare);
    compare.confidence = Some(Confidence::Guessing);
    compare.result.extend(result(&[
        ("src/components/settings/panels/SyncSettingsPanel.tsx", true),
        ("src/i18n/en.json", true),
        ("src/i18n/pt.json", true),
        ("docs/sync.md", true),
    ]));
}

fn nothing_right(compare: &mut Compare) {
    compare.confidence = Some(Confidence::Certain);
    compare.why = "The queue worker also runs pull(). A retry there reads the same data again. push() holds only the writes.".to_string();
    compare.follow_up = Some("Why not the queue?".to_string());
    compare.guess = guess(&[("In the queue worker that calls sync", false)]);
    compare.result = result(&[("Only in push()", true)]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn compare_screens() {
    preview_scene("2-compare", "2-compare", compared(|_| {}));
    let right = compared(|compare| {
        compare.result = result(&[("push()", false)]);
        compare.pins.truncate(1);
    });
    preview_scene("59-compare-folded", "59-compare-folded", right);
    let gap = compared(|compare| {
        compare.guess.clear();
        compare.confidence = None;
        compare.pins.clear();
    });
    let gap = Scene {
        said: Some(NO_GUESS_IS_HERE),
        ..gap
    };
    preview_scene("60-compare-gap", "60-compare-gap", gap);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn compare_states_screens() {
    preview_scene("176-nothing-right", STATES, compared(nothing_right));
    preview_scene("176-several-files", STATES, compared(several_files));
    preview_scene("176-more-than-five", STATES, compared(eight_files));
    let smallest = Scene {
        window: (1_180., 860.),
        ..compared(several_files)
    };
    preview_scene("176-smallest-thread", STATES, smallest);
}

fn not_checked(compare: &mut Compare) {
    compare.not_checked = true;
    compare.why.clear();
    compare.follow_up = None;
    compare.practice_due = None;
    compare.pins.clear();
    compare.guess = guess(&[("Only in push(), not in pull()", false)]);
    compare.result = result(&[("src/sync/client.ts", false), ("src/lib/net.ts", false)]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn compare_not_checked_screens() {
    preview_scene("242-your-guess", NOT_CHECKED, compared(not_checked));
    let no_guess = Scene {
        said: Some(NO_GUESS_IS_HERE),
        ..compared(|compare| {
            not_checked(compare);
            compare.guess.clear();
            compare.confidence = None;
        })
    };
    preview_scene("242-no-guess", NOT_CHECKED, no_guess);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn pin_screens() {
    let lines_gone = |count: usize| {
        compared(move |compare| {
            compare.pins.truncate(count);
            for pin in &mut compare.pins {
                pin.text = "gone".to_string();
            }
        })
    };
    preview_scene("180-one-pin", LINE_GONE, lines_gone(1));
    preview_scene("180-two-pins", LINE_GONE, lines_gone(2));
    let smallest = Scene {
        window: (1_180., 860.),
        acts: vec![Act::Point(1_010., 105.), Act::Wait],
        ..lines_gone(2)
    };
    preview_scene("180-smallest-pane", LINE_GONE, smallest);
}
