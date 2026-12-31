use tako_protocol::code;

use super::*;
use crate::pages::Page;

const PAGE: &str = "progress/20-progress.png";
const STATES: &str = "progress/263-progress-states.png";
const LEDGER_AND_PET: &str = "progress/264-ledger-and-pet.png";
const NARROW: f32 = 900.;
const TALL: f32 = 1000.;
const SYNC: &str = "github.com/acme/sync-service";
const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";

struct Look {
    name: &'static str,
    mockup: &'static str,
    width: f32,
    height: f32,
    month: Result<Value, &'static str>,
    debt: Result<Value, &'static str>,
    later: Option<Value>,
}

fn ago(days: i64) -> String {
    let ago = jiff::ZonedDateTime::now().checked_sub(jiff::Span::new().days(days));
    ago.expect("a day").timestamp().to_string()
}

fn first_day() -> String {
    let today = jiff::ZonedDateTime::now().date();
    today.first_of_month().to_string()
}

fn share(answers: u32, percent: Option<u8>) -> Value {
    json!({"answers": answers, "percent": percent})
}

fn tentacles(concepts: &[&str], pale: &[&str]) -> Vec<Value> {
    let grown = concepts.iter();
    grown
        .map(|concept| json!({"concept": concept, "check_is_due": pale.contains(concept)}))
        .collect()
}

const FIVE: [&str; 5] = [
    "retries",
    "idempotency",
    "auth tokens",
    "queues",
    "cache keys",
];

fn full_month() -> Value {
    json!({
        "first_day": first_day(),
        "shipped": {"pull_requests": 14, "repos": 4},
        "predictions": {"this_month": share(26, Some(62)), "last_month": share(25, Some(48))},
        "concepts": {"proven": 9, "new": 3},
        "practice": {"items": 41, "most": "while_arms_worked"},
        "learning_took": {"seconds_in_tasks": 6000, "seconds_in_practice": 7800},
        "pet": {
            "mastered": 5, "tentacles": tentacles(&FIVE, &[]),
            "next": {"concept": "dead letters", "levels_to_go": 2},
        },
    })
}

fn first_month() -> Value {
    json!({
        "first_day": first_day(),
        "shipped": {"pull_requests": 0, "repos": 0},
        "predictions": {"this_month": share(2, None), "last_month": share(0, None)},
        "concepts": {"proven": 0, "new": 0},
        "practice": {"items": 0, "most": null},
        "learning_took": {"seconds_in_tasks": 45, "seconds_in_practice": 0},
        "pet": {"mastered": 0, "tentacles": [], "next": null},
    })
}

fn other_month(pet: &Value) -> Value {
    json!({
        "first_day": first_day(),
        "shipped": {"pull_requests": 1, "repos": 1},
        "predictions": {"this_month": share(25, Some(48)), "last_month": share(26, Some(62))},
        "concepts": {"proven": 9, "new": 0},
        "practice": {"items": 41, "most": "with_no_arm_working"},
        "learning_took": {"seconds_in_tasks": 0, "seconds_in_practice": 1500},
        "pet": pet,
    })
}

fn all_eight() -> Value {
    let mut concepts = FIVE.to_vec();
    concepts.extend(["sync conflicts", "locks", "back-pressure"]);
    json!({"mastered": 12, "tentacles": tentacles(&concepts, &[]), "next": null})
}

fn two_pale() -> Value {
    json!({"mastered": 5, "tentacles": tentacles(&FIVE, &["idempotency", "queues"]), "next": null})
}

fn black_box(repo: &str, path: &str, days: i64, learning_off: bool) -> Value {
    json!({
        "repo": repo, "path": path, "times": 3, "since": ago(days), "session": null,
        "learning_off": learning_off,
    })
}

fn skip(repo: &str, file: &str, question: &str, days: i64, how: &str) -> Value {
    json!({
        "debt": file, "question": question, "at": ago(days), "repo": repo, "files": [file],
        "concepts": [], "session": null, "how": how,
    })
}

fn debt(black_boxes: &[Value], skipped: &[Value]) -> Value {
    json!({"black_boxes": black_boxes, "skipped": skipped})
}

fn merge() -> Value {
    black_box(API, "services/merge.ts", 18, false)
}

fn dns() -> Value {
    black_box(WEB, "lib/dns.ts", 9, true)
}

fn skips() -> Vec<Value> {
    vec![
        skip(WEB, "src/list.tsx", "explain_back", 4, "skipped"),
        skip(WEB, "src/form.tsx", "explain_back", 4, "skipped"),
        skip(SYNC, "src/sync/cache.ts", "guess", 0, "peeked"),
    ]
}

fn full_ledger() -> Value {
    debt(&[merge(), dns()], &skips())
}

fn long_ledger() -> Value {
    let mut boxes = vec![merge(), dns()];
    let more = ["a.ts", "b.ts", "c.ts", "d.ts", "e.ts", "f.ts", "g.ts"];
    boxes.extend(more.map(|path| black_box(SYNC, path, 1, false)));
    let mut skipped = skips();
    skipped.push(skip(SYNC, "queue.ts", "hypothesis", 2, "learning_off"));
    skipped.push(skip(SYNC, "batch.ts", "review", 1, "not_checked"));
    debt(&boxes, &skipped)
}

fn answer(takod: &FakeTakod, method: &'static str, reply: &Result<Value, &'static str>) {
    match reply {
        Ok(reply) => takod.set_reply(method, reply.clone()),
        Err(why) => takod.fail_with(method, RpcError::new(code::INTERNAL_ERROR, *why)),
    }
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    answer(&takod, method::PROGRESS_MONTH, &look.month);
    answer(&takod, method::LEARNER_DEBT, &look.debt);
    let connector = Arc::new(FakeConnector::new(takod.clone(), true));
    let window = open_workspace_of(look.width, look.height, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::Progress), cx);
    });
    if let Some(later) = &look.later {
        takod.set_reply(method::LEARNER_DEBT, later.clone());
        takod.notify_app(
            method::LEARNER_CHANGED,
            Some(json!({"repos": [], "concepts": []})),
        );
        cx.run_until_parked();
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: &Look) {
    let light = render_look(ThemeMode::Light, look);
    let dark = render_look(ThemeMode::Dark, look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn look(name: &'static str, mockup: &'static str) -> Look {
    Look {
        name,
        mockup,
        width: SCREEN_WIDTH,
        height: SCREEN_HEIGHT,
        month: Ok(full_month()),
        debt: Ok(full_ledger()),
        later: None,
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn progress_page_screens() {
    let refused = "can't read ~/.tako/learner/events.jsonl: Permission denied";
    preview(&look("20-progress", PAGE));
    preview(&Look {
        month: Ok(first_month()),
        debt: Ok(debt(&[], &[])),
        ..look("263-first-month", STATES)
    });
    preview(&Look {
        width: NARROW,
        height: TALL,
        ..look("263-narrow", STATES)
    });
    preview(&Look {
        month: Err(refused),
        debt: Err(refused),
        ..look("263-failed", STATES)
    });
    preview(&Look {
        month: Ok(other_month(&all_eight())),
        debt: Ok(long_ledger()),
        ..look("264-long-ledger", LEDGER_AND_PET)
    });
    preview(&Look {
        month: Ok(other_month(&two_pale())),
        later: Some(debt(&[dns()], &skips())),
        ..look("264-cleared", LEDGER_AND_PET)
    });
}

const WORDS: &str = "It keeps the last answer, so two tabs ask the server once.";
const CACHE: &str = "src/sync/cache.ts";

fn sample_story() -> Value {
    json!({
        "why": [], "side_effects": [], "revision": 1,
        "main": [{
            "repo": SYNC, "worktree": sample_folder("sync-service"), "what": null,
            "paths": [CACHE],
        }],
    })
}

fn render_card(mode: ThemeMode, replies: &[Value]) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    let mut owed = skip(SYNC, CACHE, "guess", 0, "peeked");
    owed["session"] = json!(SAMPLE_SESSION);
    takod.set_reply(method::PROGRESS_MONTH, full_month());
    takod.set_reply(method::LEARNER_DEBT, debt(&[], &[owed]));
    takod.set_reply(method::STORY_GET, sample_story());
    let connector = Arc::new(FakeConnector::new(takod.clone(), true));
    let window = open_workspace(connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::Progress), cx);
    });
    change_workspace(window, &mut cx, |workspace, _, cx| {
        let page = workspace.progress_page().clone();
        page.update(cx, |page, cx| page.start(cx));
    });
    takod.set_reply(method::LEARNER_DEBT, debt(&[merge(), dns()], &skips()[1..]));
    for reply in replies {
        match reply.as_str() {
            Some(why) => {
                let error = RpcError::new(code::INTERNAL_ERROR, why);
                takod.fail_with(method::LEARNER_CLEAR, error);
            }
            None => takod.set_reply(method::LEARNER_CLEAR, reply.clone()),
        }
        change_workspace(window, &mut cx, |workspace, window, cx| {
            let card = workspace.session_view().read(cx).clear_card().clone();
            card.update(cx, |card, cx| card.write_and_check(WORDS, window, cx));
        });
    }
    picture_of(&mut cx, window.into())
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn clear_card_screens() {
    let right = json!({"kind": "right", "why": "It keeps one answer for all tabs."});
    let gap = json!({"kind": "gap", "gap": "Why does it keep it by tab? See cache.ts:31"});
    let not_checked = json!({"kind": "not_checked", "why": "no_agent_is_ready"});
    let looks = [
        ("264-clear-one", vec![]),
        ("264-right", vec![right]),
        ("264-one-gap", vec![gap.clone()]),
        ("264-it-stays", vec![gap.clone(), gap]),
        ("264-not-checked", vec![not_checked]),
        ("264-not-saved", vec![json!("No space left on device")]),
    ];
    for (name, replies) in looks {
        let light = render_card(ThemeMode::Light, &replies);
        let dark = render_card(ThemeMode::Dark, &replies);
        write_pictures(name, LEDGER_AND_PET, &light, &dark, &output_folder());
    }
}
