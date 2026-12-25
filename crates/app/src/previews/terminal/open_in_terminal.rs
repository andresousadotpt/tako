use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::terminal::TerminalExit;
use tako_protocol::trust::{RepoTrust, TrustState};
use tako_protocol::types::RunningCli;

use super::*;

const OPEN_AN_ARM: &str = "terminal/127-open-in-terminal.png";
const IN_ITS_CLI: &str = "terminal/128-arm-in-its-cli.png";
const CANT_OPEN: &str = "terminal/130-arm-cant-open.png";
const WORKTREE_NOT_TRUSTED: &str = "repo-trust/136-arm-config-not-trusted.png";
const AFTER_THE_CLICK: &str = "terminal/131-after-the-click.png";
const CLI_ENDS: &str = "terminal/132-cli-ends.png";
const AGENT_CLI: &str = "terminal/72-agent-cli.png";
const PALETTE_TOP: f32 = 140.;
const LEFT: f32 = 48.;
const RIGHT: f32 = 728.;
const THREAD_LEFT: f32 = 256.;
const SIDE_PANE_LEFT: f32 = SCREEN_WIDTH - 580.;
const COPY: Point<f32> = point(SCREEN_WIDTH - PANEL.width + 608., 287.);

const fn top_right_corner(height: f32) -> Frame {
    Frame {
        window: size_of(SCREEN_WIDTH, SCREEN_HEIGHT),
        crop: Some(area(SCREEN_WIDTH - PANEL.width, 0., PANEL.width, height)),
    }
}

const fn thread(top: f32, height: f32) -> Frame {
    Frame {
        window: size_of(SCREEN_WIDTH, SCREEN_HEIGHT),
        crop: Some(area(THREAD_LEFT, top, PANEL.width, height)),
    }
}

fn arm(name: &str, agent: &str, folder: &str) -> Value {
    let mut arm = sample_arm(name, agent, false);
    arm["repo"] = json!(format!("github.com/example/{folder}"));
    arm["has_agent_session"] = json!(true);
    arm
}

fn four_arms() -> Vec<Value> {
    let mut tester = arm("tester", "claude-code", "sync-service");
    tester["in_turn"] = json!(true);
    vec![
        arm("writer", "claude-code", "sync-service"),
        arm("reviewer", "claude-code", "api"),
        tester,
        arm("reader", "own-agent", "sync-service"),
    ]
}

fn writer_with(field: &str, value: &Value) -> Vec<Value> {
    let mut arms = four_arms();
    arms[0][field] = value.clone();
    arms
}

fn set_arms(takod: &FakeTakod, arms: &[Value]) {
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service"), sample_folder("api")],
            "repos": [],
            "mode": "ask",
            "model": null,
            "arms": arms,
        }),
    );
    set_agents(takod, true);
}

fn set_agents(takod: &FakeTakod, on_path: bool) {
    let mut claude = sample_agent("claude-code", "Claude Code");
    claude["attach"]["on_path"] = json!(on_path);
    let mut own = sample_agent("own-agent", "My agent");
    own["attach"] = json!(null);
    takod.set_reply(method::AGENT_LIST, json!({"agents": [claude, own]}));
}

fn with_four_arms(takod: &FakeTakod) {
    set_arms(takod, &four_arms());
}

fn with_writer_in_its_cli(takod: &FakeTakod) {
    set_arms(takod, &writer_with("state", &json!("attached")));
}

fn with_an_untrusted_repo(takod: &FakeTakod) {
    with_four_arms(takod);
    takod.set_repo_trust_report(RepoTrust {
        folder: sample_folder("sync-service"),
        repo: Some(RepoId("github.com/example/sync-service".to_string())),
        state: TrustState::Untrusted,
        digest: "3f1c".to_string(),
        items: Vec::new(),
        changes: Vec::new(),
        arm: None,
    });
}

fn with_a_changed_worktree(takod: &FakeTakod) {
    with_four_arms(takod);
    takod.set_repo_trust_report(RepoTrust {
        folder: sample_folder("sync-service"),
        repo: Some(RepoId("github.com/example/sync-service".to_string())),
        state: TrustState::Changed,
        digest: "3f1c".to_string(),
        items: Vec::new(),
        changes: Vec::new(),
        arm: Some(ArmId("writer".to_string())),
    });
}

fn writers_cli() -> Value {
    let mut terminal = sample_terminal("1", "sync-service", "Claude Code");
    terminal["arm"] = json!("writer");
    terminal["folder"] = arm("writer", "claude-code", "sync-service")["worktree"].clone();
    terminal
}

fn ended_cli(exit: TerminalExit) -> Value {
    let mut terminal = writers_cli();
    terminal["exit"] = json!(exit);
    terminal
}

fn dev_server() -> Value {
    sample_terminal("2", "web", "npm run dev")
}

fn open_the_box(stage: &mut Stage) {
    stage.press("cmd-t");
}

fn box_setup(prepare: fn(&FakeTakod)) -> Setup {
    Setup {
        terminals: Vec::new(),
        output: "",
        prepare,
        act: open_the_box,
    }
}

fn preview_box(name: &str, file: &'static str, at: (f32, f32), height: f32, setup: &Setup) {
    let drawn = part_of(file, area(at.0, at.1, PANEL.width, height));
    preview_terminal(name, drawn, top_right_corner(height), setup);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn open_in_terminal_screens() {
    let several = box_setup(with_four_arms);
    preview_box(
        "127-several-arms",
        OPEN_AN_ARM,
        (LEFT, 148.),
        462.,
        &several,
    );
    let copied = Setup {
        act: |stage| {
            open_the_box(stage);
            stage.click(COPY);
            stage.settle();
        },
        ..box_setup(with_four_arms)
    };
    preview_box("127-copied", OPEN_AN_ARM, (LEFT, 148.), 462., &copied);
    let works = Setup {
        act: |stage| {
            open_the_box(stage);
            stage.press("down");
            stage.press("down");
        },
        ..several
    };
    preview_box("127-works-now", OPEN_AN_ARM, (RIGHT, 148.), 462., &works);
    let no_cli = box_setup(|takod| {
        set_arms(takod, &[arm("reader", "own-agent", "sync-service")]);
    });
    preview_box("127-no-cli", OPEN_AN_ARM, (LEFT, 656.), 376., &no_cli);
    let elsewhere = box_setup(with_writer_in_its_cli);
    preview_box(
        "127-in-another-terminal",
        OPEN_AN_ARM,
        (RIGHT, 656.),
        376.,
        &elsewhere,
    );
    let in_the_tab = Setup {
        terminals: vec![writers_cli()],
        ..elsewhere
    };
    preview_box(
        "127-in-the-terminal-tab",
        OPEN_AN_ARM,
        (LEFT, 1079.),
        332.,
        &in_the_tab,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arm_that_cant_open_screens() {
    let untrusted = box_setup(with_an_untrusted_repo);
    preview_box("130-not-trusted", CANT_OPEN, (LEFT, 148.), 377., &untrusted);
    let changed = box_setup(with_a_changed_worktree);
    preview_box(
        "136-open-in-terminal",
        WORKTREE_NOT_TRUSTED,
        (LEFT, 148.),
        377.,
        &changed,
    );
    let not_prompted = Setup {
        act: |stage| {
            open_the_box(stage);
            stage.press("down");
        },
        ..box_setup(|takod| {
            let mut arms = four_arms();
            arms[1]["has_agent_session"] = json!(false);
            set_arms(takod, &arms);
        })
    };
    preview_box(
        "130-not-prompted",
        CANT_OPEN,
        (RIGHT, 148.),
        377.,
        &not_prompted,
    );
    let waits = box_setup(|takod| set_arms(takod, &writer_with("prompt_waits", &json!(true))));
    preview_box("130-prompt-waits", CANT_OPEN, (LEFT, 571.), 377., &waits);
    let not_on_path = box_setup(|takod| {
        with_four_arms(takod);
        set_agents(takod, false);
    });
    preview_box(
        "130-not-on-path",
        CANT_OPEN,
        (RIGHT, 571.),
        377.,
        &not_on_path,
    );
    let limit = Setup {
        act: |stage| {
            open_the_box(stage);
            stage.press("enter");
        },
        ..box_setup(|takod| {
            with_four_arms(takod);
            takod.fail_with(method::TERMINAL_OPEN, RpcError::too_many_terminals(50));
        })
    };
    preview_box("130-limit", CANT_OPEN, (LEFT, 994.), 505., &limit);
    let protection = box_setup(|takod| {
        with_four_arms(takod);
        takod.fail_with(method::TERMINAL_LIST, RpcError::system_protection_is_off());
    });
    preview_box(
        "130-protection-off",
        CANT_OPEN,
        (RIGHT, 994.),
        505.,
        &protection,
    );
}

fn render_while_it_opens(mode: ThemeMode) -> Picture {
    let frame = top_right_corner(505.);
    let mut stage = Stage::open(mode, frame, &box_setup(with_four_arms));
    let window = stage.window.into();
    let enter = Keystroke::parse("enter").expect("the keystroke doesn't parse");
    let image = stage
        .cx
        .update_window(window, |_, window, cx| {
            window.dispatch_keystroke(enter, cx);
            window.draw(cx).clear(cx);
            window.render_to_image()
        })
        .expect("can't press the keys")
        .expect("can't render the window");
    let picture = Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    };
    crop(&picture, frame.crop.expect("the frame has a crop"), SCALE)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn after_the_click_screens() {
    let failed = Setup {
        act: |stage| {
            open_the_box(stage);
            stage.press("enter");
        },
        ..box_setup(|takod| {
            with_four_arms(takod);
            let failed = RpcError::cant_start_shell(CantStartShellData {
                command: PathBuf::from("claude"),
                reason: "too many open files".to_string(),
            });
            takod.fail_with(method::TERMINAL_OPEN, failed);
        })
    };
    preview_box("131-failed", AFTER_THE_CLICK, (RIGHT, 148.), 505., &failed);
    let no_arm = Setup {
        act: |stage| {
            stage.point_at(point(SCREEN_WIDTH - 80., 24.));
            stage.cx.advance_clock(Duration::from_secs(1));
            stage.settle();
        },
        ..box_setup(|takod| set_arms(takod, &[]))
    };
    preview_box("131-no-arm", AFTER_THE_CLICK, (LEFT, 699.), 110., &no_arm);
    save_preview(
        "131-opening",
        part_of(AFTER_THE_CLICK, area(LEFT, 148., PANEL.width, 505.)),
        &render_while_it_opens(ThemeMode::Light),
        &render_while_it_opens(ThemeMode::Dark),
    );
}

fn preview_panel(name: &str, file: &'static str, at: Area, terminals: Vec<Value>) {
    let setup = Setup {
        terminals,
        output: outputs::ENDED_CLI,
        prepare: with_four_arms,
        act: pick_the_first,
    };
    preview_terminal(name, part_of(file, at), PANEL_WITHOUT_TABS, &setup);
}

fn crash(stage: &mut Stage) {
    pick_the_first(stage);
    stage
        .takod
        .set_reply(method::TERMINAL_LIST, json!({"terminals": []}));
    stage.connector.close_shells();
    stage.takod.crash();
    for _ in 0..4 {
        stage.settle();
        stage.cx.advance_clock(Duration::from_secs(1));
    }
}

fn preview_crash(name: &str, at: Area, terminals: Vec<Value>) {
    let setup = Setup {
        terminals,
        output: outputs::ENDED_CLI,
        prepare: with_four_arms,
        act: crash,
    };
    preview_terminal(name, part_of(CLI_ENDS, at), PANEL_WITHOUT_TABS, &setup);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn cli_end_screens() {
    let ends = [
        ("128-error", IN_ITS_CLI, TOP_RIGHT, TerminalExit::Code(1)),
        ("132-signal", CLI_ENDS, TOP_LEFT, TerminalExit::Signal(9)),
        ("132-code-0", CLI_ENDS, TOP_RIGHT, TerminalExit::Code(0)),
    ];
    for (name, file, at, exit) in ends {
        preview_panel(name, file, at, vec![ended_cli(exit), dev_server()]);
    }
    preview_crash("132-crash-only-a-cli", BOTTOM_LEFT, vec![writers_cli()]);
    let shell = sample_terminal("3", "sync-service", "zsh");
    preview_crash(
        "132-crash-with-shells",
        BOTTOM_RIGHT,
        vec![writers_cli(), dev_server(), shell],
    );
}

fn old_takod_with(takod: &FakeTakod, terminals: Vec<RunningTerminal>) {
    takod.fail_hello_with(RpcError::protocol_mismatch(
        PROTOCOL,
        MismatchData {
            takod_protocol: PROTOCOL - 1,
            takod_version: "0.1.0".to_string(),
            arms: 0,
            bots: 0,
            shells: terminals.len() as u32,
        },
    ));
    takod.set_status(Status {
        shells: terminals.len() as u32,
        terminals,
        ..Status::default()
    });
}

fn running_cli() -> RunningTerminal {
    RunningTerminal {
        terminal: TerminalId("1".to_string()),
        session: SessionId("sync-service".to_string()),
        folder: Some(sample_folder("sync-service")),
        repo: None,
        cli: Some(RunningCli {
            arm: ArmId("writer".to_string()),
            agent_name: "Claude Code".to_string(),
            repo: RepoId("github.com/example/sync-service".to_string()),
        }),
        title: "Claude Code".to_string(),
        session_title: Some("Add retry to sync client".to_string()),
    }
}

fn running_shell(folder: &str, title: &str, session_title: &str) -> RunningTerminal {
    RunningTerminal {
        terminal: TerminalId(title.to_string()),
        session: SessionId(folder.to_string()),
        folder: Some(sample_folder(folder)),
        repo: Some(RepoId(format!("github.com/example/{folder}"))),
        cli: None,
        title: title.to_string(),
        session_title: Some(session_title.to_string()),
    }
}

fn question(prepare: fn(&FakeTakod)) -> Setup {
    Setup {
        terminals: Vec::new(),
        output: "",
        prepare,
        act: no_act,
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn cli_question_screens() {
    let close = Setup {
        terminals: vec![writers_cli()],
        output: outputs::ENDED_CLI,
        prepare: with_writer_in_its_cli,
        act: |stage| {
            stage.change(|workspace, window, cx| {
                let pane = workspace.session_view().read(cx).side_pane().clone();
                let tab = pane.read(cx).terminal().clone();
                tab.update(cx, |tab, cx| tab.close_the_picked(cx));
                window.refresh();
            });
            stage.settle();
        },
    };
    preview_terminal(
        "128-close",
        part_of(IN_ITS_CLI, TOP_LEFT),
        around_a_dialog(107.),
        &close,
    );
    preview_terminal(
        "132-restart-only-a-cli",
        part_of(CLI_ENDS, area(LEFT, 924., PANEL.width, PANEL.height)),
        around_a_dialog(82.),
        &question(|takod| old_takod_with(takod, vec![running_cli()])),
    );
    preview_terminal(
        "132-restart-with-shells",
        part_of(CLI_ENDS, area(RIGHT, 924., PANEL.width, PANEL.height)),
        around_a_dialog(48.),
        &question(|takod| {
            let shells = [
                running_shell("web", "npm run dev", "Add retry to sync client"),
                running_shell("api", "cargo watch", "Why is the cache cold?"),
            ];
            old_takod_with(takod, [running_cli()].into_iter().chain(shells).collect());
        }),
    );
}

fn show_writers_card(stage: &mut Stage) {
    stage.change(|workspace, _, cx| {
        workspace.session_view().update(cx, |view, cx| {
            view.pick_and_open_card(ArmId("writer".to_string()), cx);
        });
    });
    stage.settle();
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arm_in_its_cli_screens() {
    let elsewhere = Setup {
        terminals: Vec::new(),
        output: "",
        prepare: with_writer_in_its_cli,
        act: show_writers_card,
    };
    let height = SCREEN_HEIGHT - TOP_BAR;
    let drawn = |file, left, top| part_of(file, area(left, top, PANEL.width, 338.));
    let frame = thread(TOP_BAR, height);
    preview_terminal(
        "128-in-another-terminal",
        drawn(IN_ITS_CLI, LEFT, 536.),
        frame,
        &elsewhere,
    );
    let in_the_tab = Setup {
        terminals: vec![writers_cli(), dev_server()],
        output: outputs::ENDED_CLI,
        act: |stage| {
            stage.click(point(SIDE_PANE_LEFT + 60., TOP_BAR + TAB_BAR + 18.));
            show_writers_card(stage);
        },
        ..elsewhere
    };
    let whole = part_of(AGENT_CLI, area(LEFT, 148., PANEL.width, 704.));
    preview_terminal("72-agent-cli", whole, WHOLE_WINDOW, &in_the_tab);
    let ready = Setup {
        prepare: with_four_arms,
        ..elsewhere
    };
    preview_terminal(
        "128-attach-on-the-card",
        drawn(IN_ITS_CLI, RIGHT, 536.),
        frame,
        &ready,
    );
}

fn search_for_open_in_terminal(stage: &mut Stage) {
    open_palette_with("open in terminal", stage.window, &mut stage.cx);
    stage.settle();
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn open_in_terminal_palette_screens() {
    let with_arms = Setup {
        act: search_for_open_in_terminal,
        ..box_setup(with_four_arms)
    };
    let around_the_palette = Frame {
        crop: Some(area(
            (SCREEN_WIDTH - PANEL.width) / 2.,
            PALETTE_TOP - 48.,
            PANEL.width,
            PANEL.height,
        )),
        ..WHOLE_WINDOW
    };
    let drawn = |left| part_of(IN_ITS_CLI, area(left, 924., PANEL.width, PANEL.height));
    preview_terminal("128-palette", drawn(LEFT), around_the_palette, &with_arms);
    let no_arm = Setup {
        act: search_for_open_in_terminal,
        ..box_setup(|takod| set_arms(takod, &[]))
    };
    preview_terminal(
        "128-palette-no-arm",
        drawn(RIGHT),
        around_the_palette,
        &no_arm,
    );
}
