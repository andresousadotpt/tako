use gpui::Keystroke;
use tako_protocol::code;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{
    ChangeKind, DiffLine, DiffRun, LineChange, RepoTrust, RepoTrustFile, TrustChange, TrustItem,
    TrustPlace, TrustState,
};

use super::*;

const CLAUDE_CODE: &str = "Claude Code";
const MCP: &str = ".agents/mcp.json";
const FORMAT_HOOK: &str = ".claude/hooks/format.sh";
const CHECK_HOOK: &str = ".claude/hooks/check-format.sh";
const SETTINGS: &str = ".claude/settings.json";
const ACME: &str = "acme-agent";

const CHECK_LINES: [&str; 15] = [
    "#!/bin/sh",
    "set -eu",
    "",
    "changed=$(git diff --name-only)",
    "",
    "for file in $changed; do",
    "  case \"$file\" in",
    "    *.ts | *.tsx)",
    "      npx prettier --check \"$file\"",
    "      ;;",
    "    *.css)",
    "      npx stylelint \"$file\"",
    "      ;;",
    "    *.md)",
    "      npx prettier --check --prose-wrap=never \"$file\"",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    ShowAll,
    Reload,
    PutOff,
    OpenCard,
    Pick(&'static str),
    Press(&'static str),
}

struct Sample {
    arms: Vec<Value>,
    reports: Vec<RepoTrust>,
    steps: &'static [Step],
}

fn item(path: &str, agent: Option<&str>, text: &str) -> TrustItem {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    TrustItem {
        path: PathBuf::from(path),
        hash: path.to_string(),
        line_count: lines.len() as u32,
        lines,
        warnings: Vec::new(),
        agents: agent.map(str::to_string).into_iter().collect(),
    }
}

fn mcp_item() -> TrustItem {
    item(
        MCP,
        None,
        "postgres: postgres-mcp --read-only. Env: DATABASE_URL",
    )
}

fn hook_item() -> TrustItem {
    item(FORMAT_HOOK, Some(CLAUDE_CODE), "#!/bin/sh\nnpm run format")
}

fn settings_item() -> TrustItem {
    let text = "{\n  \"permissions\": { \"allow\": [\"Bash(npm test *)\"] }\n}";
    item(SETTINGS, Some(CLAUDE_CODE), text)
}

fn long_item() -> TrustItem {
    TrustItem {
        line_count: 412,
        ..item(CHECK_HOOK, Some(CLAUDE_CODE), &CHECK_LINES[..10].join("\n"))
    }
}

fn change(path: &str, kind: ChangeKind, agent: Option<&str>, diff: &str) -> TrustChange {
    let lines: Vec<DiffLine> = diff
        .lines()
        .map(|line| {
            let (mark, text) = line.split_at(1);
            DiffLine {
                change: match mark {
                    "+" => LineChange::Added,
                    "-" => LineChange::Removed,
                    _ => LineChange::Same,
                },
                text: text.to_string(),
            }
        })
        .collect();
    let count = |change| lines.iter().filter(|line| line.change == change).count() as u32;
    TrustChange {
        path: PathBuf::from(path),
        kind,
        line_count: lines.len() as u32,
        added: count(LineChange::Added),
        removed: count(LineChange::Removed),
        lines,
        warnings: Vec::new(),
        agents: agent.map(str::to_string).into_iter().collect(),
    }
}

fn hook_change() -> TrustChange {
    let diff = " #!/bin/sh\n-npm run format\n+npm run format -- src";
    change(FORMAT_HOOK, ChangeKind::Changed, Some(CLAUDE_CODE), diff)
}

fn hook_change_again() -> TrustChange {
    let diff = " #!/bin/sh\n-npm run format\n+npm run format -- src\n+npm run lint";
    change(FORMAT_HOOK, ChangeKind::Changed, Some(CLAUDE_CODE), diff)
}

fn mcp_change() -> TrustChange {
    let diff = " \"command\": \"postgres-mcp\",\n-\"args\": [\"--read-only\"]\n+\"args\": [\"--read-only\", \"--schema=sync\"]";
    change(MCP, ChangeKind::Changed, None, diff)
}

fn folder_report(items: Vec<TrustItem>, changes: Vec<TrustChange>) -> RepoTrust {
    RepoTrust {
        folder: sample_folder("sync-service"),
        arm: None,
        repo: Some(RepoId("github.com/acme/sync-service".to_string())),
        state: if changes.is_empty() {
            TrustState::Untrusted
        } else {
            TrustState::Changed
        },
        digest: "3f1c".to_string(),
        items,
        changes,
    }
}

fn arm_report(arm: &str, changes: Vec<TrustChange>) -> RepoTrust {
    RepoTrust {
        arm: Some(ArmId(arm.to_string())),
        ..folder_report(Vec::new(), changes)
    }
}

fn arm_with(name: &str, config: &str) -> Value {
    let mut arm = sample_arm(name, "claude-code", true);
    arm["config"] = json!(config);
    arm
}

fn waiting_arm(name: &str) -> Value {
    arm_with(name, "off")
}

fn stopped_arm(name: &str) -> Value {
    let mut arm = sample_arm(name, "claude-code", false);
    arm["state"] = json!("stopped");
    arm
}

fn acme_arm() -> Value {
    let mut arm = waiting_arm("writer");
    arm["agent"] = json!(ACME);
    arm["state"] = json!("failed");
    arm["in_turn"] = json!(false);
    arm["failure"] = json!({
        "arm": "writer",
        "code": code::NOT_TRUSTED,
        "message": "writer can't start. Acme Agent can't skip the config in writer's worktree, and it isn't what you trusted.",
        "stderr": "",
        "at": "2026-12-22T09:42:00Z",
    });
    arm
}

fn acme_report() -> RepoTrust {
    let diff =
        " \"hooks\": {\n-  \"afterEdit\": \"npm run format\"\n+  \"afterEdit\": \"npm run lint\"";
    let changed = change(
        ".acme/settings.json",
        ChangeKind::Changed,
        Some("Acme Agent"),
        diff,
    );
    arm_report("writer", vec![changed])
}

fn reader_and(writer: Value) -> Vec<Value> {
    vec![
        sample_arm("reader", "claude-code", false),
        writer,
        stopped_arm("tester"),
    ]
}

fn about_the_repo(report: RepoTrust, steps: &'static [Step]) -> Sample {
    Sample {
        arms: reader_and(sample_arm("writer", "codex", true)),
        reports: vec![report],
        steps,
    }
}

fn about_the_writer(changes: Vec<TrustChange>, steps: &'static [Step]) -> Sample {
    Sample {
        arms: reader_and(waiting_arm("writer")),
        reports: vec![arm_report("writer", changes)],
        steps,
    }
}

fn takod_for(sample: &Sample) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service"), sample_folder("web")],
            "repos": [],
            "mode": "ask",
            "model": null,
            "arms": sample.arms,
        }),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [
            sample_agent("claude-code", CLAUDE_CODE),
            sample_agent("codex", "Codex"),
            sample_agent(ACME, "Acme Agent"),
        ]}),
    );
    if sample.arms.iter().any(|arm| arm["agent"] == ACME) {
        takod.set_reply(method::ARM_HISTORY, json!({"updates": []}));
    }
    for report in &sample.reports {
        takod.set_repo_trust_report(report.clone());
    }
    takod.set_repo_trust_file(Path::new(CHECK_HOOK), whole_check_hook());
    takod
}

fn whole_check_hook() -> RepoTrustFile {
    let rest = (CHECK_LINES.len()..412).map(|line| format!("# Step {line}"));
    let lines: Vec<String> = CHECK_LINES
        .iter()
        .map(|line| line.to_string())
        .chain(rest)
        .collect();
    RepoTrustFile {
        runs: vec![DiffRun {
            change: LineChange::Same,
            text: lines.join("\n"),
        }],
    }
}

fn ask_about_the_repo(takod: &FakeTakod, cx: &mut HeadlessAppContext) {
    let notice = json!({
        "folder": sample_folder("sync-service"),
        "arm": null,
        "repo": null,
        "state": "untrusted",
    });
    takod.notify_app(method::REPO_TRUST_ASKED, Some(notice));
    cx.run_until_parked();
}

fn take(
    step: Step,
    takod: &FakeTakod,
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
) {
    if step == Step::Reload {
        let items = [
            TrustItem {
                hash: "changed".to_string(),
                ..hook_item()
            },
            mcp_item(),
            settings_item(),
        ];
        takod.set_repo_trust_report(RepoTrust {
            digest: "8d02".to_string(),
            ..folder_report(items.to_vec(), vec![hook_change_again()])
        });
        return ask_about_the_repo(takod, cx);
    }
    if let Step::Press(keys) = step {
        let keys = Keystroke::parse(keys).expect("the keystroke doesn't parse");
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(keys, cx)
        })
        .expect("can't press the keys");
        return cx.run_until_parked();
    }
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.session_view().update(cx, |view, cx| match step {
                Step::Pick(arm) => view.pick(Target::Arm(ArmId(arm.to_string())), cx),
                Step::OpenCard => view.set_card(Some(ArmId("writer".to_string())), cx),
                Step::PutOff => view
                    .trust_prompt()
                    .clone()
                    .update(cx, |prompt, cx| prompt.put_off(cx)),
                Step::ShowAll => view.trust_prompt().clone().update(cx, |prompt, cx| {
                    let file = (format!("What {CLAUDE_CODE} loads"), CHECK_HOOK.into());
                    prompt.toggle_file(file, cx)
                }),
                Step::Reload | Step::Press(_) => {}
            })
        })
    })
    .expect("can't act in the window");
    cx.run_until_parked();
}

fn render_sample(mode: ThemeMode, sample: &Sample) -> Picture {
    let mut cx = headless_app();
    let takod = takod_for(sample);
    takod.set_settings_file(appearance_setting(mode));
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod.clone(), true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.select(Screen::session().selection, cx)
        })
    })
    .expect("can't select in the window");
    cx.run_until_parked();
    let asks_about_the_repo = sample
        .reports
        .iter()
        .any(|report| matches!(report.place(), TrustPlace::Folder(_)));
    if asks_about_the_repo {
        ask_about_the_repo(&takod, &mut cx);
    }
    for step in sample.steps {
        take(*step, &takod, window, &mut cx);
    }
    let image = cx
        .capture_screenshot(window.into())
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

fn preview_sample(name: &str, sample: &Sample) {
    let folder = output_folder();
    for (mode, suffix) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let picture = render_sample(mode, sample);
        write_png(&picture, &folder.join(format!("{name}-{suffix}.png")));
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn trust_a_repo_screens() {
    let first_time = folder_report(vec![mcp_item(), hook_item(), settings_item()], Vec::new());
    let all_items = || vec![mcp_item(), hook_item(), settings_item()];
    let changed = folder_report(all_items(), vec![mcp_change(), hook_change()]);
    let one_changed = folder_report(all_items(), vec![hook_change()]);
    let long = || folder_report(vec![long_item()], Vec::new());
    let states = [
        ("first-time", about_the_repo(first_time.clone(), &[])),
        ("changed", about_the_repo(changed, &[])),
        ("long-file", about_the_repo(long(), &[])),
        ("show-all", about_the_repo(long(), &[Step::ShowAll])),
        ("reloaded", about_the_repo(one_changed, &[Step::Reload])),
        ("not-now", about_the_repo(first_time, &[Step::PutOff])),
    ];
    for (name, sample) in states {
        preview_sample(&format!("134-trust-repo-{name}"), &sample);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn trust_an_arm_screens() {
    let removed = change(
        ".claude/agents/reviewer.md",
        ChangeKind::Removed,
        Some(CLAUDE_CODE),
        "----\n-name: reviewer\n-tools: Read, Grep\n----",
    );
    let new = change(
        ".mcp.json",
        ChangeKind::New,
        Some(CLAUDE_CODE),
        "+{\n+  \"mcpServers\": { \"docs\": { \"command\": \"docs-mcp\" } }\n+}",
    );
    let names = ["writer", "tester", "reviewer"];
    let several = Sample {
        arms: std::iter::once(sample_arm("reader", "claude-code", false))
            .chain(names.map(waiting_arm))
            .collect(),
        reports: names
            .map(|name| arm_report(name, vec![hook_change()]))
            .to_vec(),
        steps: &[Step::Pick("writer")],
    };
    let trusted = Sample {
        arms: reader_and(arm_with("writer", "on_at_next_start")),
        reports: Vec::new(),
        steps: &[Step::Pick("writer")],
    };
    let not_now = &[Step::PutOff, Step::OpenCard];
    let states = [
        ("changed", about_the_writer(vec![hook_change()], &[])),
        ("new-and-removed", about_the_writer(vec![removed, new], &[])),
        ("several", several),
        ("not-now", about_the_writer(vec![hook_change()], not_now)),
        ("trusted", trusted),
    ];
    for (name, sample) in states {
        preview_sample(&format!("135-trust-arm-{name}"), &sample);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arm_that_cant_start_screens() {
    let with_steps = |steps| Sample {
        arms: reader_and(acme_arm()),
        reports: vec![acme_report()],
        steps,
    };
    preview_sample("136-cant-start", &with_steps(&[Step::PutOff]));
    preview_sample("136-its-prompt", &with_steps(&[]));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arm_whose_cli_stays_closed_screen() {
    let mut writer = sample_arm("writer", "claude-code", false);
    writer["has_agent_session"] = json!(true);
    let prompt = Sample {
        arms: reader_and(writer),
        reports: vec![arm_report("writer", vec![hook_change()])],
        steps: &[
            Step::Pick("writer"),
            Step::Press("cmd-t"),
            Step::Press("enter"),
        ],
    };
    preview_sample("not-drawn-cli-prompt", &prompt);
}

const KEYCHAIN_WARNING: &str = "Repo files can't use Keychain values.";
const TOO_BIG_WARNING: &str =
    "This file is over 1 MiB, so tako can't show it. When it changes, tako asks again.";
const LINK_WARNING: &str =
    "This link points outside the repo. The agent may follow it, but tako can't see changes there.";
const BROKEN_LINK_WARNING: &str =
    "This link is broken. The agent may follow it later, but tako can't see changes there.";

fn warned(item: TrustItem, warning: &str) -> TrustItem {
    TrustItem {
        warnings: vec![warning.to_string()],
        ..item
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn trust_warning_screens() {
    let server = item(
        MCP,
        None,
        "docs: npx -y docs-mcp --key ${keychain:docs-key}",
    );
    let words = item(".claude/skills/spelling/words.txt", Some(CLAUDE_CODE), "");
    let linked = item(
        ".claude/skills/review",
        Some(CLAUDE_CODE),
        "~/shared/skills/review",
    );
    let broken = item(
        ".claude/skills/release",
        Some(CLAUDE_CODE),
        "../../shared/release",
    );
    let files = vec![
        warned(server, KEYCHAIN_WARNING),
        warned(words, TOO_BIG_WARNING),
    ];
    let links = vec![
        warned(linked, LINK_WARNING),
        warned(broken, BROKEN_LINK_WARNING),
    ];
    for (name, items) in [("files", files), ("links", links)] {
        let sample = about_the_repo(folder_report(items, Vec::new()), &[]);
        preview_sample(&format!("not-drawn-warning-{name}"), &sample);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arm_that_cant_start_in_a_repo_you_havent_trusted_screen() {
    let mut writer = acme_arm();
    writer["config"] = json!("on");
    writer["failure"]["message"] = json!(
        "writer can't start. Acme Agent can't skip the config in sync-service, and you haven't trusted it."
    );
    let settings = item(
        ".acme/settings.json",
        Some("Acme Agent"),
        "{ \"hooks\": { \"afterEdit\": \"npm run format\" } }",
    );
    let sample = Sample {
        arms: reader_and(writer),
        reports: vec![folder_report(vec![settings], Vec::new())],
        steps: &[Step::PutOff, Step::Pick("writer")],
    };
    preview_sample("not-drawn-cant-start-repo", &sample);
}
