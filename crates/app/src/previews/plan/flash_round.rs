use super::*;

const MOCKUP: &str = "practice-and-learning/261-flash-rounds.png";
const QUIET: Duration = Duration::from_secs(10);
const QUESTION: &str = "tries = 3 and every call fails. How many times does sleep() run?";
const CODE: &str = "for (i = 0; i < tries; i++)\n  try { return await fn() }\n  catch (e) { await sleep(backoff(i)) }";

type Change = fn(&FakeTakod);

struct Look {
    name: &'static str,
    items: usize,
    item: Value,
    answer: Value,
    arms: Vec<Value>,
    size: (f32, f32),
    then: Change,
    does: &'static [&'static str],
}

fn looks_like(name: &'static str) -> Look {
    Look {
        name,
        items: 3,
        item: trace(),
        answer: result("right"),
        arms: working(3),
        size: (SCREEN_WIDTH, SCREEN_HEIGHT),
        then: |_| {},
        does: &[],
    }
}

fn working(arms: usize) -> Vec<Value> {
    ["writer", "tester", "reviewer"][..arms]
        .iter()
        .map(|name| sample_arm(name, "claude-code", true))
        .collect()
}

fn item(format: &str, question: &str, code: Option<&str>, asks: Value) -> Value {
    json!({"item": {
        "item": {"repo": repo(SYNC), "name": format}, "format": format,
        "question": question, "code": code, "error": null, "has_changed": false, "asks": asks,
        "source": {"kind": "lines", "path": "lib/net.ts", "lines": "41-45", "commit": "3f2c1ab9"},
        "read_this": [],
    }})
}

fn trace() -> Value {
    let asks = json!({"kind": "choice", "choices": ["2", "3", "4"]});
    item("trace", QUESTION, Some(CODE), asks)
}

fn flashcard() -> Value {
    let today = jiff::ZonedDateTime::now().date();
    let day = |days: i64| {
        let day = today.checked_add(jiff::Span::new().days(days));
        day.expect("a day").to_string()
    };
    let days = json!({"forgot": day(1), "with_effort": day(9), "easily": day(21)});
    let asks = json!({"kind": "rating", "back": "It throws the last error.", "days": days});
    let question = "What does withRetry() do after the last failed try?";
    item("flashcard", question, None, asks)
}

fn result(verdict: &str) -> Value {
    json!({
        "verdict": {"kind": verdict}, "answer": "It sleeps after the last try too.",
        "right": {"kind": "choice", "choice": 1}, "tried": null, "diff": null,
        "comes_back": null,
    })
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = takod_with(&task("plan-running", |_| {}), json!(look.arms));
    takod.set_reply(method::ARM_HISTORY, json!({"updates": []}));
    takod.set_reply(method::PRACTICE_OFFER, json!({"items": look.items}));
    takod.set_reply(method::PRACTICE_QUICK_ITEM, look.item.clone());
    takod.set_reply(method::PRACTICE_ANSWER, look.answer.clone());
    takod.set_settings_file(appearance_setting(mode));
    (look.then)(&takod);
    let (width, height) = look.size;
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace_of(width, height, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, window, cx| {
        window.activate_window();
        workspace.select(Selection::Session(SessionId(PLAN_SESSION.to_string())), cx);
    });
    for _ in 0..2 {
        picture_of(window, &mut cx);
        cx.run_until_parked();
    }
    cx.advance_clock(QUIET);
    cx.run_until_parked();
    for step in look.does {
        change_workspace(window, &mut cx, |workspace, window, cx| {
            let round = workspace.session_view().read(cx).flash_round().clone();
            round.update(cx, |round, cx| round.do_in_a_preview(step, window, cx));
        });
        picture_of(window, &mut cx);
        cx.run_until_parked();
    }
    picture_of(window, &mut cx)
}

fn preview(look: Look) {
    let light = render_look(ThemeMode::Light, &look);
    let dark = render_look(ThemeMode::Dark, &look);
    write_pictures(look.name, MOCKUP, &light, &dark, &output_folder());
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn flash_round_screens() {
    preview(looks_like("261-offer"));
    preview(Look {
        items: 1,
        arms: working(1),
        ..looks_like("261-one-item")
    });
    preview(Look {
        does: &["start"],
        ..looks_like("261-pick-one")
    });
    preview(Look {
        does: &["start", "pick 1"],
        ..looks_like("261-right")
    });
    preview(Look {
        answer: result("wrong"),
        does: &["start", "pick 0"],
        ..looks_like("261-wrong")
    });
    let card = |name| Look {
        item: flashcard(),
        ..looks_like(name)
    };
    preview(Look {
        does: &["start"],
        ..card("261-flashcard")
    });
    preview(Look {
        does: &["start", "flip"],
        ..card("261-rate-yourself")
    });
    preview(Look {
        size: (1_180., 860.),
        does: &["start", "flip"],
        ..card("261-rate-yourself-smallest-window")
    });
    preview(Look {
        does: &["start", "too-hard"],
        ..looks_like("261-too-hard")
    });
    preview(Look {
        does: &["start", "flag"],
        ..looks_like("261-flag")
    });
    preview(Look {
        does: &["start", "arms are done"],
        ..looks_like("261-arms-are-done")
    });
    preview(Look {
        then: |takod| {
            let error = RpcError::internal("No space left on device");
            takod.fail_with(method::PRACTICE_ANSWER, error);
        },
        does: &["start", "pick 1"],
        ..looks_like("261-not-saved")
    });
    preview(Look {
        answer: result("wrong"),
        size: (1_180., 860.),
        does: &["start", "pick 0"],
        ..looks_like("261-smallest-window")
    });
}
