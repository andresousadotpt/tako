use tako_protocol::trace::HowFound;
use tako_testkit::{TraceMoment, asks_after, sample_trace};

use super::*;

const MOCKUP: &str = "practice-and-learning/272-trace.png";
const TWO: [HowFound; 2] = [HowFound::AtOnce; 2];
const ALL: [HowFound; 4] = [
    HowFound::AtOnce,
    HowFound::AtOnce,
    HowFound::WithAHint,
    HowFound::AtOnce,
];

fn trace(name: &'static str, moment: &TraceMoment) -> Look {
    Look {
        task: Some(of_acme(sample_trace(moment))),
        arms: &["reader-1"],
        change: reads_files,
        ..look(name, MOCKUP, LessonMoment::Reads)
    }
    .after(18)
}

fn reads_files(takod: &FakeTakod) {
    let reads = (0..23).map(|file| {
        json!({
            "sessionUpdate": "tool_call",
            "toolCallId": format!("call-{file}"),
            "title": format!("Read file {file}"),
            "kind": "read",
            "status": "completed",
            "locations": [{"path": format!("/w/src/{file}.ts")}],
        })
    });
    let updates: Vec<Value> = reads.collect();
    takod.set_reply(method::ARM_HISTORY, json!({"updates": updates}));
}

fn asks(hint: bool, not_in: Option<usize>, about_your_guess: bool) -> TraceMoment {
    TraceMoment::Asks {
        found: TWO.to_vec(),
        hint,
        not_in,
        about_your_guess,
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn trace_screens() {
    let about_the_guess = asks(false, None, true);
    preview(trace("272-path", &about_the_guess));
    preview(Look {
        does: vec![Does::PicksAFile(5)],
        ..trace("272-file", &asks_after(&TWO))
    });
    preview(trace("272-not-here", &asks(false, Some(2), false)));
    preview(trace("272-hint", &asks(true, None, false)));
    let shown = [HowFound::AtOnce, HowFound::AtOnce, HowFound::Shown];
    preview(trace("272-shown", &asks_after(&shown)));
    preview(trace("272-ended", &TraceMoment::Ended(ALL.to_vec())));
    preview(trace("272-reads", &TraceMoment::Reads).after(25));
    preview(trace("272-no-path", &TraceMoment::NoPath));
    preview(trace("272-done", &TraceMoment::Done).after(2));
    preview(Look {
        size: SMALLEST,
        ..trace("272-smallest-window", &about_the_guess)
    });
    preview(Look {
        size: NARROW,
        ..trace("272-narrow", &asks_after(&TWO))
    });
    preview(Look {
        size: NARROW,
        does: vec![Does::OpensTheMap],
        ..trace("272-narrow-map", &asks_after(&TWO))
    });
}
