use super::*;
use crate::pages::Page;

const PRACTICE: &str = "practice-and-learning/17-practice.png";
const ANSWERED: &str = "practice-and-learning/245-after-you-answer.png";
const REST: &str = "practice-and-learning/246-the-rest.png";
const DRILL: &str = "practice-and-learning/259-no-ai-drill.png";
const DRILL_STATES: &str = "practice-and-learning/260-no-ai-drill-states.png";
const TALL: f32 = 1000.;
const SYNC: &str = "github.com/acme/sync-service";
const API: &str = "github.com/acme/api";

struct Look {
    name: &'static str,
    mockup: &'static str,
    items: Vec<Value>,
    answers: Vec<(&'static str, Value)>,
    clicks: &'static [&'static str],
}

fn day(days: i64) -> String {
    let today = jiff::ZonedDateTime::now().date();
    today
        .checked_add(jiff::Span::new().days(days))
        .expect("a day")
        .to_string()
}

fn days() -> Value {
    json!({"forgot": day(1), "with_effort": day(5), "easily": day(14)})
}

fn item(repo: &str, name: &str, format: &str, question: &str, asks: Value) -> Value {
    let path = if repo == API {
        "routes/sync.ts"
    } else {
        "lib/net.ts"
    };
    json!({
        "item": {"repo": repo, "name": name}, "format": format, "question": question,
        "code": null, "error": null, "has_changed": false, "asks": asks,
        "source": {"kind": "lines", "path": path, "lines": "41-45", "commit": "3f2c1ab9"},
        "read_this": [
            {"url": "https://example.com/idempotent-requests", "look_for": "What the server does with a key it knows", "minutes": 3},
            {"url": "https://example.org/rfc9110#section-9.2.2", "look_for": "Which methods you can send twice", "minutes": 2},
        ],
    })
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

fn flashcard() -> Value {
    let back = "It throws the last error, so the caller knows that the write failed.";
    let asks = json!({"kind": "rating", "back": back, "days": days()});
    let question = "What does withRetry() do after the last failed try?";
    item(SYNC, "flashcard", "flashcard", question, asks)
}

fn explain() -> Value {
    let question = "Why does a sync write need an idempotency key?";
    item(
        API,
        "explain",
        "explain",
        question,
        json!({"kind": "words"}),
    )
}

fn trace() -> Value {
    let question = "tries = 3 and every call fails. How many times does sleep() run?";
    let code = "for (i = 0; i < tries; i++)\n  try { return await fn() }\n  catch (e) {\n    await sleep(backoff(i))\n  }";
    let asks = json!({"kind": "choice", "choices": ["1", "2", "3"]});
    with(
        item(SYNC, "trace", "trace", question, asks),
        "code",
        json!(code),
    )
}

fn order() -> Value {
    let lines = json!([
        "const key = req.header(KEY)",
        "await save(req.body)",
        "if (await seen(key)) return",
        "await remember(key)",
    ]);
    let question = "Rebuild the server's duplicate check.";
    item(
        API,
        "order",
        "order_lines",
        question,
        json!({"kind": "order", "lines": lines}),
    )
}

fn choice() -> Value {
    let choices = json!([
        "The newest timestamp",
        "The higher version number",
        "The first to reach the server",
    ]);
    let question = "Two devices edit one note offline. Who wins?";
    let asks = json!({"kind": "choice", "choices": choices});
    item(API, "choice", "multiple_choice", question, asks)
}

fn gap() -> Value {
    let question = "Fill the blank so the delay doubles each try.";
    let code = "function backoff(i: number) {\n  return 200 * ____\n}";
    let asks = json!({"kind": "gap", "command": "npm test net.test.ts"});
    with(
        item(SYNC, "gap", "coding", question, asks),
        "code",
        json!(code),
    )
}

fn break_it() -> Value {
    let question = "This line changes. Which test catches it?";
    let code = "- if (await seen(key)) return 200\n+ if (false) return 200";
    let choices = json!(["saves once on retry", "sends a key", "none of them"]);
    let asks = json!({"kind": "choice", "choices": choices});
    with(
        item(API, "break", "break_it", question, asks),
        "code",
        json!(code),
    )
}

fn error() -> Value {
    let question = "The Writer hit this error. What caused it?";
    let choices = json!([
        "A call was never awaited",
        "The server was down",
        "The key was empty"
    ]);
    let asks = json!({"kind": "choice", "choices": choices});
    let error = "× saves once on retry\nexpected 200\nreceived Promise {<pending>}";
    let item = item(SYNC, "error", "multiple_choice", question, asks);
    let item = with(item, "error", json!(error));
    with(
        item,
        "source",
        json!({"kind": "command", "command": "npm test"}),
    )
}

fn changed() -> Value {
    let item = item(SYNC, "changed", "explain", "", json!({"kind": "words"}));
    with(item, "has_changed", json!(true))
}

fn result(verdict: Value, answer: &str, comes_back: Option<i64>) -> Value {
    json!({
        "verdict": verdict, "answer": answer, "right": null, "tried": null, "diff": null,
        "comes_back": comes_back.map(day),
    })
}

fn right() -> Value {
    json!({"kind": "right"})
}

fn wrong() -> Value {
    json!({"kind": "wrong"})
}

fn rate_yourself() -> Value {
    json!({"kind": "rate_yourself", "days": days()})
}

fn click(window: gpui::WindowHandle<Workspace>, selector: &str, cx: &mut HeadlessAppContext) {
    let found = window.update(cx, |workspace, window, cx| {
        workspace
            .practice_page()
            .clone()
            .update(cx, |page, cx| page.do_in_a_preview(selector, window, cx))
    });
    found.expect("the window is open");
    cx.run_until_parked();
}

fn render_look(mode: ThemeMode, look: &Look, list: &Value) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::PRACTICE_LIST, list.clone());
    takod.set_reply(
        method::PRACTICE_SOURCE,
        json!({"text": "async function push(batch) {\n  const key = keyOf(batch)\n  return withRetry(() =>\n    send(batch, key))\n}"}),
    );
    takod.set_reply(method::PRACTICE_OPEN_DRILL, around_the_drill());
    let connector = Arc::new(FakeConnector::new(takod.clone(), true));
    let window = open_workspace_of(SCREEN_WIDTH, TALL, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::Practice), cx);
    });
    for (does, answer) in &look.answers {
        takod.set_reply(method::PRACTICE_ANSWER, answer.clone());
        click(window, does, &mut cx);
    }
    for does in look.clicks {
        click(window, does, &mut cx);
    }
    picture_of(&mut cx, window.into())
}

fn preview_list(look: &Look, list: &Value) {
    let light = render_look(ThemeMode::Light, look, list);
    let dark = render_look(ThemeMode::Dark, look, list);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn preview(look: &Look) {
    let list = json!({"ready": look.items, "next": day(4), "broken": []});
    preview_list(look, &list);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn practice_page_screens() {
    preview(&Look {
        name: "17-practice",
        mockup: PRACTICE,
        items: vec![
            flashcard(),
            explain(),
            trace(),
            order(),
            choice(),
            gap(),
            break_it(),
        ],
        answers: Vec::new(),
        clicks: &[],
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn practice_answered_screens() {
    let mut traced = result(wrong(), "It sleeps after the last try too.", Some(1));
    traced["right"] = json!({"kind": "choice", "choice": 2});
    let mut ordered = result(wrong(), "Look for the key before you save.", Some(1));
    ordered["right"] = json!({"kind": "order", "lines": [
        "const key = req.header(KEY)",
        "if (await seen(key)) return",
        "await save(req.body)",
        "await remember(key)",
    ]});
    let mut filled = result(rate_yourself(), "", None);
    filled["right"] = json!({"kind": "gap", "text": "  return 200 * 2 ** i"});
    let mut passed = result(right(), "", Some(5));
    passed["tried"] = json!({"kind": "passed", "says": "2 ** i"});
    let mut failed = result(wrong(), "", Some(1));
    failed["tried"] = json!({
        "kind": "failed", "says": "2 ** i",
        "output": "× doubles each try\nexpected 1600, got 1200",
    });
    let gap_named = |name: &str| with(gap(), "item", json!({"repo": SYNC, "name": name}));
    let stored = "After a failed write, the client sends it again with the same key.";
    let named = |name: &str| with(explain(), "item", json!({"repo": API, "name": name}));
    let gap = "The server must remember the keys it has seen. routes/sync.ts:31";
    let close = json!({"kind": "close", "gap": gap});
    let missed = json!({"kind": "wrong", "gap": "A retry sends the same note, not a new one."});
    preview(&Look {
        name: "245-after-you-answer",
        mockup: ANSWERED,
        items: vec![
            trace(),
            explain(),
            named("close"),
            order(),
            flashcard(),
            named("explain-2"),
            self::gap(),
            named("wrong"),
            gap_named("runs-now"),
            gap_named("passes"),
            gap_named("fails"),
        ],
        answers: vec![
            ("pick trace 1", traced),
            (
                "write explain So a retry doesn't save the same note twice.",
                result(right(), stored, Some(5)),
            ),
            (
                "write close The client sends the same key each try.",
                result(close, stored, Some(2)),
            ),
            (
                "write wrong So each retry saves a new note.",
                result(missed, stored, Some(1)),
            ),
            ("check order", ordered),
            (
                "write explain-2 So a retry doesn't save it twice.",
                result(rate_yourself(), stored, None),
            ),
            ("write gap i * 2", filled),
            ("write passes (1 << i)", passed),
            ("write fails i * 2", failed),
        ],
        clicks: &["flip flashcard", "run runs-now (1 << i)"],
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn practice_rest_screens() {
    let mut caused = result(right(), "", Some(5));
    caused["right"] = json!({"kind": "choice", "choice": 0});
    caused["diff"] = json!("client.ts\n- return send(key)\n+ return await send(key)");
    let mut changes = result(right(), "", None);
    changes["diff"] = json!("- while (true) {\n+ while (tries < 5) {\n    await send(batch)");
    let error_2 = with(error(), "item", json!({"repo": SYNC, "name": "error-2"}));
    let changed_2 = with(
        changed(),
        "item",
        json!({"repo": SYNC, "name": "changed-2"}),
    );
    let hard = with(flashcard(), "item", json!({"repo": SYNC, "name": "hard"}));
    let look = |name, clicks| Look {
        name,
        mockup: REST,
        items: vec![flashcard(), trace(), order()],
        answers: Vec::new(),
        clicks,
    };
    let list = json!({
        "ready": [error(), error_2, changed(), changed_2, hard, flashcard()],
        "next": null,
        "broken": [{
            "path": "/Users/example/.tako/practice/why-a-key.md", "line": 4, "column": null,
            "message": "it has no value.",
        }],
    });
    preview_list(
        &Look {
            answers: vec![
                ("pick error-2 0", caused),
                ("write changed-2 It stops after five tries now", changes),
            ],
            ..look(
                "246-changed-and-aside",
                &["too-hard hard", "flag flashcard"],
            )
        },
        &list,
    );
    preview(&look("246-read-this", &["read-this flashcard"]));
    preview(&look("246-source", &["source flashcard"]));
    preview(&look("246-filter", &["filter"]));
    preview(&Look {
        items: Vec::new(),
        ..look("246-nothing-ready", &[])
    });
}

const YOURS: &str = "  const wait = 200 * 2 ** i\\n  return Math.min(wait, MAX_DELAY)";
const NOT_DONE: &str = "  const wait = 200 * 2 ** i\\n  return Math.min(wait, ";
const WRONG: &str = "  return 200 * 2 ** i";
const NEXT_TO_IT: &str = "  return Math.min(200 * 2 ** i, MAX_DELAY)";

fn drill() -> Value {
    named_drill("drill")
}

fn named_drill(name: &str) -> Value {
    let question = "Rebuild backoff(). It doubles the wait on each try, and never waits longer than MAX_DELAY.";
    let asks = json!({"kind": "drill", "command": "npm test net.test.ts"});
    let code = "export function backoff(i: number): number {\n  ____\n}";
    with(
        item(SYNC, name, "drill", question, asks),
        "code",
        json!(code),
    )
}

fn around_the_drill() -> Value {
    json!({
        "above": [
            "// Tries a call again when it fails. Waits longer each time.",
            "import { sleep } from \"./time\"", "", "const MAX_DELAY = 5_000", "",
            "export function backoff(i: number): number {",
        ],
        "below": [
            "}", "", "export async function withRetry<T>(", "  fn: () => Promise<T>,",
            "  tries = 3,", "): Promise<T> {", "  for (let i = 0; i < tries; i++) {",
            "    try {", "      return await fn()", "    } catch (err) {",
            "      if (i === tries - 1) throw err", "      await sleep(backoff(i))",
            "    }", "  }", "}",
        ],
        "first_line": 1, "indent": "  ", "comes_back_late": day(2),
    })
}

fn body_of(mut answered: Value) -> Value {
    answered["right"] = json!({"kind": "body", "text": NEXT_TO_IT});
    answered
}

fn drill_passed() -> Value {
    let mut passed = body_of(result(right(), "", Some(5)));
    passed["tried"] = json!({"kind": "passed", "says": NEXT_TO_IT});
    passed
}

fn drill_failed() -> Value {
    let mut failed = result(json!({"kind": "try_again"}), "", None);
    let output = "× never waits longer than MAX_DELAY\nexpected 5000, got 6400\nexpect(backoff(5)).toBe(5_000)";
    failed["tried"] = json!({"kind": "failed", "says": null, "output": output});
    failed
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn practice_drill_screens() {
    let steps = |seconds: u64, text: &str, then: &str| -> &'static [&'static str] {
        let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        let mut steps = vec![
            "open-drill drill",
            leak(format!("drill drill {seconds} {text}")),
        ];
        steps.extend((!then.is_empty()).then(|| leak(format!("end-drill drill {then}"))));
        Box::leak(steps.into_boxed_slice())
    };
    let looks = [
        ("259-no-ai-drill", DRILL, steps(48, NOT_DONE, ""), None),
        (
            "260-passed",
            DRILL_STATES,
            steps(200, YOURS, "run"),
            Some(drill_passed()),
        ),
        (
            "260-failed",
            DRILL_STATES,
            steps(175, WRONG, "run"),
            Some(drill_failed()),
        ),
        (
            "260-time-is-up",
            DRILL_STATES,
            steps(320, NOT_DONE, ""),
            None,
        ),
        (
            "260-looked",
            DRILL_STATES,
            steps(175, WRONG, "look"),
            Some(body_of(result(wrong(), "", Some(1)))),
        ),
        (
            "260-compare-it-yourself",
            DRILL_STATES,
            steps(200, YOURS, "run"),
            Some(body_of(result(rate_yourself(), "", None))),
        ),
    ];
    for (name, mockup, clicks, answer) in looks {
        let answers = match (answer, clicks) {
            (Some(answer), [first, ..]) => vec![(*first, answer)],
            _ => Vec::new(),
        };
        let clicks = &clicks[answers.len()..];
        preview(&Look {
            name,
            mockup,
            items: vec![drill()],
            answers,
            clicks,
        });
    }
    preview(&Look {
        name: "260-cards",
        mockup: DRILL_STATES,
        items: ["new", "started", "passed", "looked"]
            .map(named_drill)
            .to_vec(),
        answers: vec![
            ("open-drill passed", drill_passed()),
            ("drill passed 200 return 1", drill_passed()),
            ("end-drill passed run", drill_passed()),
            ("end-drill passed leave", drill_passed()),
            ("open-drill looked", body_of(result(wrong(), "", Some(1)))),
            (
                "end-drill looked look",
                body_of(result(wrong(), "", Some(1))),
            ),
            ("end-drill looked leave", Value::Null),
        ],
        clicks: &[
            "open-drill started",
            "drill started 48 return 1",
            "end-drill started leave",
        ],
    });
}
