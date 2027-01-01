use gpui::KeyUpEvent;
use tako_protocol::blank::BlankState;
use tako_protocol::explain::ExplainState;
use tako_protocol::learning_session::{DueItem, Form};
use tako_testkit::{LessonMoment, sample_check, sample_due_item, sample_lesson, sample_versions};

use super::*;

mod trace;

const FIRST_HALF: &str = "practice-and-learning/269-learning-session.png";
const SECOND_HALF: &str = "practice-and-learning/270-do-it-and-close.png";
const NARROW: (f32, f32) = (700., 860.);
const SMALLEST: (f32, f32) = (1_180., 860.);
const SAID: &str = "The key is made before the loop, so each try sends the same one.\n\n```ts\nconst key = crypto.randomUUID()\nreturn withRetry(() => push(batch, { key }))\n```";
const LINE: &str = "Why the version goes up on a retry";

enum Does {
    PicksATopic,
    Presses(&'static str),
    Writes(&'static str),
    LooksAway,
    PicksAFile(usize),
    OpensTheMap,
}

struct Look {
    name: &'static str,
    mockup: &'static str,
    size: (f32, f32),
    task: Option<Task>,
    arms: &'static [&'static str],
    suggested: Value,
    change: fn(&FakeTakod),
    does: Vec<Does>,
}

fn look(name: &'static str, mockup: &'static str, moment: LessonMoment) -> Look {
    Look {
        name,
        mockup,
        size: (SCREEN_WIDTH, SCREEN_HEIGHT),
        task: Some(of_acme(sample_lesson(moment))),
        arms: &["researcher-1", "writer-1"],
        suggested: suggested(),
        change: |_| {},
        does: Vec::new(),
    }
}

fn first(name: &'static str, moment: LessonMoment) -> Look {
    look(name, FIRST_HALF, moment)
}

fn second(name: &'static str, moment: LessonMoment) -> Look {
    look(name, SECOND_HALF, moment)
}

fn the_pick(name: &'static str) -> Look {
    Look {
        task: None,
        does: vec![Does::PicksATopic],
        ..first(name, LessonMoment::Reads)
    }
}

impl Look {
    fn after(mut self, used: u32) -> Look {
        if let Some(own) = self.task.as_mut().and_then(|task| task.learning.as_mut()) {
            own.time.seconds = (own.minutes * 60).saturating_sub(used * 60);
        }
        self
    }
}

fn of_acme(task: Task) -> Task {
    let text = json!(task).to_string().replace("com/example/", "com/acme/");
    serde_json::from_str(&text).expect("the task is the same with another owner")
}

fn suggested() -> Value {
    let ago = |days: i64| {
        let at = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * days);
        at.to_string()
    };
    let topic = |name: &str, repo_name: &str, file: &str| json!({"name": name, "repo": repo(repo_name), "files": [file]});
    json!({"rows": [
        {
            "topic": topic("Why the version goes up", API, "lib/net.ts"),
            "why": {"kind": "still_unclear", "note": "2026-12-28-version", "at": ago(4)},
        },
        {
            "topic": topic("How the retry sends a key", SYNC, "routes/sync.ts"),
            "why": {"kind": "just_shipped", "at": ago(1)},
        },
        {
            "topic": topic("lib/cache.ts", SYNC, "lib/cache.ts"),
            "why": {"kind": "skipped", "debt": "d1", "question": "guess", "at": ago(18)},
        },
        {
            "topic": topic("lib/dns.ts", WEB, "lib/dns.ts"),
            "why": {"kind": "black_box", "times": 6},
        },
        {
            "topic": {"name": "api", "repo": repo(API)},
            "why": {
                "kind": "weakest_ability", "ability": "debugging",
                "right": {"answers": 5, "percent": 40},
            },
        },
    ]})
}

fn due(was_too_hard: bool) -> DueItem {
    let item = json!({
        "item": {"repo": repo(SYNC), "name": "trace"}, "format": "trace",
        "question": "tries = 3 and every call fails. How many times does sleep() run?",
        "code": "for (i = 0; i < tries; i++)\n  try { return await fn() }\n  catch (e) { await sleep(backoff(i)) }",
        "error": null, "has_changed": false,
        "asks": {"kind": "choice", "choices": ["2", "3", "4"]},
        "source": {"kind": "lines", "path": "lib/net.ts", "lines": "41-45", "commit": "3f2c1ab9"},
        "read_this": [],
    });
    let item = serde_json::from_value(item).expect("a practice item");
    sample_due_item(item, was_too_hard)
}

fn answered(takod: &FakeTakod) {
    let today = jiff::ZonedDateTime::now().date();
    let back = today.checked_add(jiff::Span::new().days(3));
    takod.set_reply(
        method::PRACTICE_ANSWER,
        json!({
            "verdict": {"kind": "right"}, "answer": "It sleeps after the last try too.",
            "right": {"kind": "choice", "choice": 1}, "tried": null, "diff": null,
            "comes_back": back.expect("a day").to_string(),
        }),
    );
}

fn arms(names: &[&str]) -> Value {
    let arms = names.iter().map(|name| {
        let mut arm = sample_arm(name, "claude-code", false);
        arm["repo"] = json!(repo(SYNC));
        arm
    });
    arms.collect()
}

fn takod_of(mode: ThemeMode, look: &Look) -> Arc<FakeTakod> {
    let sample = task("plan-waiting", |_| {});
    let arms = match look.task {
        Some(_) => arms(look.arms),
        None => json!([]),
    };
    let takod = takod_with(look.task.as_ref().unwrap_or(&sample), arms);
    if look.task.is_none() {
        let mut info = takod_info(&sample);
        info["task"] = Value::Null;
        takod.set_reply(method::SESSION_GET, info);
    }
    let said = json!({
        "sessionUpdate": "agent_message_chunk",
        "content": {"type": "text", "text": SAID},
    });
    takod.set_reply(method::ARM_HISTORY, json!({"updates": [said]}));
    takod.set_reply(method::LEARNING_SUGGEST, look.suggested.clone());
    takod.set_settings_file(appearance_setting(mode));
    (look.change)(&takod);
    takod
}

fn takod_info(task: &Task) -> Value {
    let repos = [SYNC, WEB, API];
    let repos = repos.map(|name| json!({"folder": sample_folder(name), "repo": repo(name)}));
    json!({
        "session": PLAN_SESSION,
        "folders": [sample_folder(SYNC)],
        "repos": repos,
        "mode": "ask",
        "model": {"agent": "claude-code", "name": "Sonnet 5.5", "effort": "medium"},
        "arms": [],
        "task": task,
    })
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let connector = Arc::new(FakeConnector::new(takod_of(mode, look), true));
    let (width, height) = look.size;
    let window = open_workspace_of(width, height, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, window, cx| {
        window.activate_window();
        workspace.select(Selection::Session(SessionId(PLAN_SESSION.to_string())), cx);
    });
    for _ in 0..2 {
        picture_of(window, &mut cx);
        cx.run_until_parked();
    }
    for step in &look.does {
        does(step, window, &mut cx);
        picture_of(window, &mut cx);
        cx.run_until_parked();
    }
    picture_of(window, &mut cx)
}

fn does(step: &Does, window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    let key = match step {
        Does::PicksATopic => return send("/learning", PLAN_SESSION, window, cx),
        Does::LooksAway => {
            return change_workspace(window, cx, |workspace, _, cx| {
                let card = workspace.session_view().read(cx).loop_run().clone();
                card.update(cx, |card, cx| card.looks_away(cx));
            });
        }
        Does::Writes(words) => {
            return change_workspace(window, cx, |workspace, window, cx| {
                let view = workspace.session_view().read(cx);
                let (explain, retro) = (view.explain_card().clone(), view.retro_card().clone());
                explain.update(cx, |card, cx| card.write(words, window, cx));
                retro.update(cx, |card, cx| card.write(words, window, cx));
            });
        }
        Does::PicksAFile(file) => {
            return change_workspace(window, cx, |workspace, _, cx| {
                let pane = workspace.session_view().read(cx).side_pane().clone();
                pane.update(cx, |pane, cx| pane.shows_the_card_of(*file, cx));
            });
        }
        Does::OpensTheMap => {
            return change_workspace(window, cx, |workspace, _, cx| {
                let pane = workspace.session_view().read(cx).side_pane().clone();
                pane.update(cx, |pane, cx| pane.pick(Tab::Map, cx));
            });
        }
        Does::Presses(key) => key,
    };
    let keystroke = Keystroke::parse(key).expect("a key");
    for event in [
        key_down(key),
        PlatformInput::KeyUp(KeyUpEvent { keystroke }),
    ] {
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(event, cx)
        })
        .expect("can't send the key to the window");
    }
}

fn preview(look: Look) {
    let light = render_look(ThemeMode::Light, &look);
    let dark = render_look(ThemeMode::Dark, &look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn learning_session_screens() {
    preview(the_pick("269-pick"));
    preview(Look {
        suggested: json!({"rows": []}),
        ..the_pick("269-nothing-to-suggest")
    });
    preview(first("269-reads", LessonMoment::Reads));
    preview(first("269-no-source", LessonMoment::HasNoSource));
    preview(first("269-pretest", LessonMoment::Asks).after(24));
    preview(first("269-answers", LessonMoment::ShowsTheAnswers).after(22));
    preview(Look {
        does: vec![Does::LooksAway],
        ..first("269-paused", LessonMoment::HasNoPart).after(18)
    });
    preview(first("269-5-minutes", LessonMoment::HasNoPart).after(5));
    preview(first("269-time-is-up", LessonMoment::HasNoPart).after(0));
    preview(first("269-no-questions", LessonMoment::HasNoQuestions).after(23));
    preview(Look {
        size: NARROW,
        ..the_pick("269-narrow-pick")
    });
    preview(Look {
        size: NARROW,
        ..first("269-narrow-pretest", LessonMoment::Asks).after(24)
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn do_it_and_close_screens() {
    let part = |state, versions| LessonMoment::YourPart { state, versions };
    let open = || part(BlankState::Open, None);
    preview(second("270-plan", LessonMoment::Plan(Form::ExampleFirst)).after(21));
    preview(second("270-your-part", open()));
    preview(Look {
        size: SMALLEST,
        ..second("270-smallest-window", open())
    });
    let gap = "It works, and it stops after the last try. One gap: a 400 is tried again too.";
    preview(second("270-gap", part(sample_check(false, gap), None)));
    let why = "Yours gives up in silence after the last try. That is the one to fix.";
    let both = || Some(sample_versions());
    preview(second("270-both", part(sample_check(false, why), both())));
    preview(second("270-no-part", LessonMoment::HasNoPart));
    preview(second(
        "270-not-checked",
        part(BlankState::NotChecked, None),
    ));
    preview(Look {
        does: vec![Does::Writes(
            "The server only sees the second try, so it can’t know.",
        )],
        ..second("270-explain", LessonMoment::Explain(ExplainState::Open)).after(9)
    });
    preview(second("270-right", LessonMoment::Right).after(7));
    let items = || vec![due(false), due(false), due(false), due(false)];
    preview(second("270-due", LessonMoment::DueItems(items())).after(6));
    preview(second("270-too-hard", LessonMoment::DueItems(vec![due(true)])).after(6));
    preview(Look {
        change: answered,
        does: vec![Does::Presses("enter"), Does::Presses("2")],
        ..second("270-is-back", LessonMoment::DueItems(vec![due(true)])).after(6)
    });
    preview(Look {
        does: vec![Does::Writes(LINE)],
        ..second("270-close", LessonMoment::Close).after(2)
    });
    preview(second("270-done", LessonMoment::Done));
    preview(Look {
        change: |takod| {
            takod.fail_with(
                method::TASK_RETRO,
                RpcError::internal("No space left on device"),
            )
        },
        does: vec![Does::Writes(LINE), Does::Presses("enter")],
        ..second("270-not-saved", LessonMoment::Close).after(2)
    });
}
