use std::time::Duration;

use gpui::{
    KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, point,
};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    ArmOff, ArmSwap, Found, LoopSource, Plan, PlanChangedReason, PlanState, Step, StepId, StepSize,
    StepState, Task,
};
use tako_protocol::types::WaitsFor;
use tako_protocol::{RpcError, Takod};
use tako_testkit::sample_task;

use super::model_names::claude_with_model_names;
use super::right_pane::{show_the_blanks_file, show_the_compared_files};
use super::terminal::{outputs, picture_of, sample_terminal, settle};
use super::*;
use crate::side_pane::Tab;
use crate::task_controls::TaskControls;

mod activity;
mod blank;
mod compare;
mod debt_reminder;
mod evidence;
mod explain;
mod flash_round;
mod found;
mod guess;
mod learning_session;
mod loop_run;
mod retro;
mod top_bar;
mod turn_on;
mod usage;

const SYNC: &str = "sync-service";
const WEB: &str = "web";
const API: &str = "api";
const PLAN_SESSION: &str = SAMPLE_SESSION;
const HANDLE: f32 = 315.;
const ROW_2: f32 = 286.;
const ROW_3: f32 = 322.;
const ROW_4: f32 = 358.;
const LONGER_THAN_THE_HOVER_DELAY: Duration = Duration::from_millis(600);
const EDIT_STEP_3: Act = Act::Click(450., ROW_3);

fn repo(name: &str) -> Option<RepoId> {
    Some(RepoId(format!("github.com/acme/{name}")))
}

fn step(number: usize, repo_name: Option<&str>, text: &str, size: StepSize) -> Step {
    Step {
        step: StepId(format!("s{number}")),
        text: text.to_string(),
        repo: repo_name.and_then(repo),
        size: Some(size),
        state: StepState::Waiting,
        changed: None,
    }
}

fn four_steps() -> Vec<Step> {
    vec![
        step(1, Some(SYNC), "Wrap push() in withRetry()", StepSize::Small),
        step(
            2,
            Some(WEB),
            "Show “Retrying…” in SyncBanner",
            StepSize::Small,
        ),
        step(
            3,
            Some(SYNC),
            "Send an idempotency key so a write lands once",
            StepSize::Medium,
        ),
        step(
            4,
            None,
            "Tests in every repo, then the Reviewer checks",
            StepSize::Medium,
        ),
    ]
}

fn five_steps() -> Vec<Step> {
    let mut steps = four_steps();
    steps[3].step = StepId("s5".to_string());
    let accept = "Accept the idempotency key in POST /sync";
    steps.insert(3, step(4, Some(API), accept, StepSize::Small));
    steps
}

fn with_repos_of_acme(mut task: Task) -> Task {
    let to_acme = |repo: &mut RepoId| repo.0 = repo.0.replace("example", "acme");
    let plan = task.plan.as_mut().expect("the sample has a plan");
    for step in &mut plan.steps {
        step.repo.iter_mut().for_each(to_acme);
    }
    for arm in &mut plan.arms {
        arm.repos.iter_mut().for_each(to_acme);
        for swap in &mut arm.swaps {
            to_acme(&mut swap.repo);
        }
    }
    for level in &mut plan.loop_choice.levels {
        level.repo.iter_mut().for_each(to_acme);
    }
    let stages = task.run.iter_mut().flat_map(|run| &mut run.stages);
    for arm in stages.flat_map(|stage| &mut stage.arms) {
        to_acme(&mut arm.repo);
    }
    for compare in &mut task.compares {
        for pin in &mut compare.pins {
            to_acme(&mut pin.repo);
        }
    }
    task
}

fn task(sample: &str, change: impl FnOnce(&mut Plan)) -> Task {
    let mut task = with_repos_of_acme(sample_task(sample));
    change(task.plan.as_mut().expect("the sample has a plan"));
    task
}

fn waiting(steps: Vec<Step>) -> Task {
    task("plan-waiting", |plan| plan.steps = steps)
}

fn after_go(change: impl FnOnce(&mut Vec<Step>)) -> Task {
    task("plan-running", |plan| {
        let mut last = plan.steps[3].clone();
        last.step = StepId("s5".to_string());
        last.repo = repo(SYNC);
        last.text = "Add the retry to the README".to_string();
        plan.steps.push(last);
        change(&mut plan.steps);
    })
}

fn no_splitter() -> Task {
    task("plan-waiting", |plan| {
        plan.steps.clear();
        plan.by = None;
        plan.found = Found {
            known: true,
            ..plan.found.clone()
        };
        for level in &mut plan.loop_choice.levels {
            if level.from == LoopSource::Repo {
                level.name = None;
            }
        }
        plan.arms.retain(|arm| arm.stage == "Write");
        for arm in &mut plan.arms {
            arm.repos.truncate(1);
        }
    })
}

fn two_repos() -> Task {
    task("plan-waiting", |plan| {
        plan.steps = four_steps();
        plan.arms[4].swaps.clear();
        for arm in &mut plan.arms {
            arm.repos.truncate(2);
        }
    })
}

fn repos_change_two_arms() -> Task {
    task("plan-waiting", |plan| {
        plan.steps = five_steps();
        let web = repo(WEB).expect("a repo");
        plan.arms[4].swaps.push(ArmSwap {
            repo: web,
            name: "ui-reviewer".to_string(),
        });
        plan.arms[5].off = Some(ArmOff::Repos(
            [SYNC, WEB].into_iter().filter_map(repo).collect(),
        ));
    })
}

fn takod_with(task: &Task, arms: Value) -> Arc<FakeTakod> {
    let takod = sample_takod();
    let names = repos_of(task);
    let folders: Vec<_> = names.iter().map(|name| sample_folder(name)).collect();
    let repos: Vec<Value> = names
        .iter()
        .map(|name| json!({"folder": sample_folder(name), "repo": repo(name)}))
        .collect();
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": PLAN_SESSION,
            "folders": folders,
            "repos": repos,
            "mode": "ask",
            "model": {"agent": "claude-code", "name": "Sonnet 5.5", "effort": "medium"},
            "arms": arms,
            "task": task,
        }),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [claude_with_model_names(), sample_agent("codex", "Codex")]}),
    );
    takod
}

fn repos_of(task: &Task) -> Vec<&'static str> {
    let arms = task.plan.iter().flat_map(|plan| &plan.arms);
    let most = arms.map(|arm| arm.repos.len()).max().unwrap_or_default();
    let all = [SYNC, WEB, API];
    all[..if most == 2 { 2 } else { 3 }].to_vec()
}

pub(super) fn while_arms_work() -> Arc<FakeTakod> {
    let arms = json!([
        sample_arm("reader", "claude-code", false),
        sample_arm("writer", "codex", true),
        sample_arm("tester", "claude-code", false),
    ]);
    takod_with(&task("plan-running", |_| {}), arms)
}

fn splitter() -> Value {
    json!([sample_arm("splitter-1", "claude-code", false)])
}

fn with_every_control(controls: &TaskControls) -> TaskControls {
    TaskControls { ..controls.clone() }
}

#[derive(Clone, Copy)]
pub(super) enum Act {
    Click(f32, f32),
    Point(f32, f32),
    Hold(f32, f32),
    DragTo(f32, f32),
    Press(&'static str),
    Scroll(f32, f32, f32),
    Wait,
}

impl Act {
    pub(super) fn events(self) -> Vec<PlatformInput> {
        match self {
            Act::Click(x, y) => {
                let position = point(px(x), px(y));
                vec![
                    move_to(x, y, None),
                    press_at(position),
                    release_at(position),
                ]
            }
            Act::Point(x, y) => vec![move_to(x, y, None)],
            Act::Hold(x, y) => {
                let held = Some(MouseButton::Left);
                vec![
                    press_at(point(px(x), px(y))),
                    move_to(x + 2., y + 2., held),
                    move_to(x + 3., y + 3., held),
                ]
            }
            Act::Press(key) => vec![key_down(key)],
            Act::Scroll(x, y, distance) => vec![PlatformInput::Scroll(ScrollEvent {
                position: point(px(x), px(y)),
                delta: ScrollDelta::Pixels(point(px(0.), px(distance))),
                ..ScrollEvent::default()
            })],
            Act::Wait => Vec::new(),
            Act::DragTo(x, y) => vec![move_to(x, y, Some(MouseButton::Left))],
        }
    }
}

fn move_to(x: f32, y: f32, pressed_button: Option<MouseButton>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent {
        position: point(px(x), px(y)),
        pressed_button,
        modifiers: Modifiers::none(),
    })
}

fn key_down(key: &'static str) -> PlatformInput {
    PlatformInput::KeyDown(KeyDownEvent {
        keystroke: Keystroke::parse(key).expect("a key"),
        is_held: false,
        prefer_character_input: false,
    })
}

fn press_at(position: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    })
}

fn release_at(position: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::none(),
        click_count: 1,
    })
}

struct Scene {
    window: (f32, f32),
    task: Task,
    arms: Value,
    activity: Vec<Value>,
    prompts: Option<Value>,
    refusal: Option<(&'static str, RpcError)>,
    acts: Vec<Act>,
    said: Option<&'static str>,
    prompt: Option<&'static str>,
    words_at_the_gate: Option<&'static str>,
    tab_next_to_terminals: Option<Tab>,
    session: &'static str,
    folders: Option<Vec<&'static str>>,
    mode: &'static str,
}

impl Scene {
    fn of(task: Task) -> Scene {
        Scene {
            window: (SCREEN_WIDTH, SCREEN_HEIGHT),
            task,
            arms: splitter(),
            activity: Vec::new(),
            prompts: None,
            refusal: None,
            acts: Vec::new(),
            said: None,
            prompt: None,
            words_at_the_gate: None,
            tab_next_to_terminals: None,
            session: PLAN_SESSION,
            folders: None,
            mode: "ask",
        }
    }

    fn with(mut self, acts: &[Act]) -> Scene {
        self.acts = acts.to_vec();
        self
    }

    fn with_terminals_and(mut self, tab: Tab) -> Scene {
        self.tab_next_to_terminals = Some(tab);
        self
    }

    fn refusing(mut self, method: &'static str, error: RpcError) -> Scene {
        self.refusal = Some((method, error));
        self
    }
}

fn show_another_session(takod: &FakeTakod, scene: &Scene, folders: &[&str]) {
    let summary = sample_summary(scene.session, folders, SessionState::Done);
    takod.set_sessions(vec![summary]);
    takod.set_reply(method::REPO_BRANCH, json!({"branch": "tako/retry"}));
    let folders: Vec<PathBuf> = folders.iter().map(|name| sample_folder(name)).collect();
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": scene.session,
            "folders": folders,
            "repos": [],
            "mode": scene.mode,
            "model": null,
            "arms": scene.arms,
            "task": scene.task,
        }),
    );
}

fn render_scene(mode: ThemeMode, scene: &Scene) -> Picture {
    let mut cx = headless_app();
    let takod = takod_with(&scene.task, scene.arms.clone());
    takod.set_reply(method::ACTIVITY_LIST, json!({"rows": scene.activity}));
    if let Some(prompts) = &scene.prompts {
        takod.set_reply(method::PERMISSION_LIST, prompts.clone());
    }
    if let Some(folders) = &scene.folders {
        show_another_session(&takod, scene, folders);
    }
    let said = scene.said.map(|text| {
        json!({
            "sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": text},
        })
    });
    let updates: Vec<Value> = said.into_iter().collect();
    takod.set_reply(method::ARM_HISTORY, json!({"updates": updates}));
    let has_changes = scene.task.guess.is_some() || !scene.task.compares.is_empty();
    if has_changes {
        show_the_compared_files(&takod);
    }
    if scene.task.blank.is_some() {
        show_the_blanks_file(&takod);
    }
    takod.set_reply(method::FILE_FIND, files_to_guess());
    if scene.task.open_guess().is_some() {
        let mut sessions = takod.list_sessions().expect("no sample sessions").sessions;
        sessions[0].waits_for = Some(WaitsFor::Guess);
        takod.set_sessions(sessions);
    }
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::LOOP_LIST, json!({"files": sample_loops()}));
    if let Some((method, error)) = &scene.refusal {
        takod.fail_with(method, error.clone());
    }
    if scene.tab_next_to_terminals.is_some() {
        cx.allow_parking();
        takod.set_reply(method::TERMINAL_LIST, two_terminals());
    }
    let connector = Arc::new(FakeConnector::new(takod, true));
    connector.set_output("1", outputs::TESTS);
    let shell_connector: Arc<dyn Connector> = connector;
    cx.update(|cx| shell::set_up(shell_connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let (width, height) = scene.window;
    let window = cx
        .open_window(size(px(width), px(height)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.select(Selection::Session(SessionId(scene.session.to_string())), cx);
            workspace.session_view().update(cx, |view, cx| {
                let controls = with_every_control(view.task_controls());
                view.connect_the_task(controls, cx)
            });
        })
    })
    .expect("can't select in the window");
    cx.run_until_parked();
    if let Some(tab) = scene.tab_next_to_terminals {
        show_the_tab(tab, window, &mut cx);
    }
    if let Some(prompt) = scene.prompt {
        send(prompt, scene.session, window, &mut cx);
    }
    if let Some(words) = scene.words_at_the_gate {
        write_at_the_gate(words, window, &mut cx);
    }
    for act in &scene.acts {
        for event in act.events() {
            picture_of(window, &mut cx);
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(event, cx)
            })
            .expect("can't send the event to the window");
        }
        if matches!(act, Act::Wait) {
            picture_of(window, &mut cx);
            cx.advance_clock(LONGER_THAN_THE_HOVER_DELAY);
        }
        cx.run_until_parked();
    }
    if scene.tab_next_to_terminals.is_some() {
        settle(window, &mut cx);
    }
    picture_of(window, &mut cx)
}

fn files_to_guess() -> Value {
    let found = |path: &str| {
        let folder = sample_folder(SYNC);
        json!({"folder": folder, "path": path, "repo": repo(SYNC)})
    };
    let files = ["src/sync/client.ts", "src/sync/queue.ts", "src/lib/net.ts"].map(found);
    json!({"files": files, "failed": [], "cut_short": []})
}

fn send(prompt: &str, session: &str, window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    let session = SessionId(session.to_string());
    cx.update(|cx| {
        window.update(cx, |workspace, window, cx| {
            let view = workspace.session_view().clone();
            view.update(cx, |view, cx| {
                view.start_task(session, prompt.to_string(), None, window, cx)
            });
        })
    })
    .expect("can't send the prompt");
    cx.run_until_parked();
}

fn write_at_the_gate(words: &str, window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    picture_of(window, cx);
    cx.update(|cx| {
        window.update(cx, |workspace, window, cx| {
            let card = workspace.session_view().read(cx).loop_run().clone();
            card.update(cx, |card, cx| card.write(words, window, cx));
        })
    })
    .expect("can't write at the gate");
    cx.run_until_parked();
}

fn sample_loops() -> Vec<Value> {
    let place = |name: &str| {
        if name == "careful" {
            json!({"source": "repo", "folder": sample_folder(WEB), "path": "careful.yaml"})
        } else {
            json!({"source": "shipped"})
        }
    };
    ["feature", "debug", "refactor", "urgent", "careful"]
        .map(|name| {
            json!({
                "name": name, "place": place(name),
                "content": {"loop": {
                    "shown_name": null, "intent": null, "learning": "auto", "model": null,
                    "entries": [],
                }},
            })
        })
        .to_vec()
}

fn two_terminals() -> Value {
    let mut dev = sample_terminal("2", WEB, "npm run dev");
    dev["program"] = json!("node");
    json!({"terminals": [sample_terminal("1", SYNC, "pnpm test"), dev]})
}

fn show_the_tab(tab: Tab, window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    picture_of(window, cx);
    cx.update(|cx| {
        window.update(cx, |workspace, window, cx| {
            window.activate_window();
            let pane = workspace.session_view().read(cx).side_pane().clone();
            pane.update(cx, |pane, cx| pane.pick(tab, cx));
        })
    })
    .expect("can't pick the tab");
    settle(window, cx);
}

fn preview_scene(name: &str, mockup: &str, scene: Scene) {
    preview_next_to(name, &format!("ship-a-feature/{mockup}.png"), &scene);
}

fn preview_next_to(name: &str, mockup: &str, scene: &Scene) {
    let folder = output_folder();
    let light = render_scene(ThemeMode::Light, scene);
    let dark = render_scene(ThemeMode::Dark, scene);
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(mockup);
    if mockup.exists() {
        write_png(
            &side_by_side(&read_png(&mockup), &half_size(&light)),
            &folder.join(format!("{name}-side-by-side.png")),
        );
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn plan_screens() {
    preview_scene("10-plan", "10-plan", Scene::of(waiting(five_steps())));
    let mut one_skipped = five_steps();
    one_skipped[1].state = StepState::Skipped;
    let over_the_third = [Act::Point(500., ROW_3)];
    preview_scene(
        "56-plan-skipped-step",
        "56-plan-skipped-step",
        Scene::of(waiting(one_skipped)).with(&over_the_third),
    );
    preview_scene(
        "57-plan-edit-step",
        "57-plan-edit-step",
        Scene::of(waiting(five_steps())).with(&[EDIT_STEP_3, Act::Click(364., 328.)]),
    );
    preview_scene(
        "58-plan-found",
        "58-plan-found",
        Scene::of(waiting(five_steps())).with(&[Act::Click(637., 169.)]),
    );
}

fn with_hidden_characters(mut steps: Vec<Step>) -> Vec<Step> {
    steps[1].text = "Show\u{200b} “Retrying…” in \u{202e}SyncBanner".to_string();
    steps[2].text = "Send an idempotency\u{3164} key 👨\u{200d}👩\u{200d}👧".to_string();
    steps
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn hidden_characters_in_a_plan_screens() {
    let plan = || Scene::of(waiting(with_hidden_characters(five_steps())));
    preview_scene("10-hidden-characters", "10-plan", plan());
    preview_scene(
        "57-hidden-characters",
        "57-plan-edit-step",
        plan().with(&[EDIT_STEP_3]),
    );
    let running = after_go(|steps| *steps = with_hidden_characters(std::mem::take(steps)));
    preview_scene(
        "171-hidden-characters",
        "171-plan-after-go",
        Scene::of(running),
    );
    let drag = [Act::Hold(HANDLE, ROW_3), Act::DragTo(332., ROW_2 - 4.)];
    preview_scene(
        "170-hidden-characters",
        "170-plan-waiting-states",
        plan().with(&drag),
    );
}

fn hidden_characters_in_the_loop() -> Task {
    let mut task = repos_change_two_arms();
    let plan = task.plan.as_mut().expect("the sample has a plan");
    plan.loop_choice.runs = "fea\u{200b}ture".to_string();
    for level in &mut plan.loop_choice.levels {
        level.name = level.name.take().map(|name| format!("{name}\u{3164}"));
    }
    plan.found.area = Some("src/\u{200b}sync/".to_string());
    plan.arms[0].name = "Rea\u{200b}der".to_string();
    plan.arms[4].swaps[0].name = "api\u{3164}-reviewer".to_string();
    task
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn hidden_characters_in_the_loop_screens() {
    let scene = || Scene::of(hidden_characters_in_the_loop());
    preview_scene("10-hidden-characters-loop", "10-plan", scene());
    preview_scene(
        "186-hidden-characters",
        "186-loop-tab",
        scene().with_terminals_and(Tab::Loop),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn unfinished_plan_screens() {
    let unfinished = |state, count| {
        task("plan-waiting", |plan| {
            plan.state = state;
            plan.steps = four_steps();
            plan.steps.truncate(count);
        })
    };
    for (name, state, count) in [
        ("169-writing", PlanState::Writing, 3),
        ("169-writing-with-no-step", PlanState::Writing, 0),
        ("169-stopped", PlanState::Stopped, 3),
        ("169-stopped-with-no-step", PlanState::Stopped, 0),
    ] {
        let scene = Scene::of(unfinished(state, count));
        preview_scene(name, "169-plan-being-written", scene);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn more_waiting_plan_screens() {
    let mut skipped = five_steps();
    for step in &mut skipped {
        step.state = StepState::Skipped;
    }
    let mockup = "170-plan-waiting-states";
    preview_scene(
        "170-every-step-skipped",
        mockup,
        Scene::of(waiting(skipped)),
    );
    let plan = || Scene::of(waiting(five_steps()));
    let drag = [Act::Hold(HANDLE, ROW_3), Act::DragTo(332., ROW_2 - 4.)];
    preview_scene("170-dragging", mockup, plan().with(&drag));
    let changed = RpcError::plan_changed(PlanChangedReason::Revision);
    let go = [Act::Click(776., 437.)];
    preview_scene(
        "170-plan-changed",
        mockup,
        plan().refusing(method::TASK_START, changed).with(&go),
    );
    let gone = RpcError::repo_not_in_session(&repo(API).expect("a repo"));
    let save = [Act::Click(450., ROW_4), Act::Press("enter")];
    preview_scene(
        "170-not-saved",
        mockup,
        plan().refusing(method::TASK_CHANGE_PLAN, gone).with(&save),
    );
    let add = [Act::Click(703., 437.)];
    preview_scene("170-new-step", mockup, plan().with(&add));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn plan_after_go_screens() {
    let mockup = "171-plan-after-go";
    let plan = || Scene::of(after_go(|_| {}));
    preview_scene(
        "171-after-go",
        mockup,
        plan().with(&[Act::Point(500., 264.)]),
    );
    let drag = [
        Act::Point(312., 288.),
        Act::Hold(312., 288.),
        Act::DragTo(332., 260.),
    ];
    preview_scene("171-dragging", mockup, plan().with(&drag));
    let started = RpcError::plan_changed(PlanChangedReason::StepStarted);
    let skip = [Act::Point(500., 264.), Act::Click(805., 264.)];
    preview_scene(
        "171-already-started",
        mockup,
        plan()
            .refusing(method::TASK_CHANGE_PLAN, started)
            .with(&skip),
    );
    let skipped = after_go(|steps| steps[4].state = StepState::Skipped);
    preview_scene("171-skipped-step", mockup, Scene::of(skipped));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_steps_screens() {
    let scene = Scene {
        arms: json!([]),
        ..Scene::of(no_splitter())
    };
    preview_scene("179-no-steps", "179-plan-no-steps", scene);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn plan_composer_off_screens() {
    let mut stopped = sample_arm("splitter-1", "claude-code", false);
    stopped["state"] = json!("stopped");
    let scene = Scene {
        arms: json!([stopped]),
        ..Scene::of(waiting(five_steps()))
    };
    preview_scene("172-plan-composer-off", "172-plan-composer-off", scene);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn narrow_plan_screens() {
    let at = |width| Scene {
        window: (width, 780.),
        ..Scene::of(two_repos())
    };
    preview_scene("173-plan-narrow", "173-plan-narrow", at(900.));
    let loop_tab = [Act::Click(361., 68.)];
    preview_scene(
        "174-loop-panel-narrow",
        "174-loop-panel-narrow",
        at(900.).with(&loop_tab),
    );
    let smallest = "175-plan-smallest-two-panes";
    preview_scene(smallest, smallest, at(1_180.));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn plan_with_terminal_screens() {
    let terminal_tab = |name, task, window, first_terminal| {
        let scene = Scene {
            window,
            ..Scene::of(task)
        };
        let scene = scene
            .with_terminals_and(Tab::Terminal)
            .with(&[first_terminal]);
        preview_scene(name, name, scene);
    };
    terminal_tab(
        "184-plan-terminal-open",
        waiting(five_steps()),
        (SCREEN_WIDTH, SCREEN_HEIGHT),
        Act::Click(930., 106.),
    );
    terminal_tab(
        "185-plan-terminal-open-narrow",
        two_repos(),
        (900., 780.),
        Act::Click(330., 106.),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn loop_tab_screens() {
    for (name, width) in [
        ("186-loop-tab", SCREEN_WIDTH),
        ("186-loop-tab-smallest", 1_180.),
    ] {
        let scene = Scene {
            window: (width, SCREEN_HEIGHT),
            ..Scene::of(repos_change_two_arms())
        };
        preview_scene(name, "186-loop-tab", scene.with_terminals_and(Tab::Loop));
    }
}
