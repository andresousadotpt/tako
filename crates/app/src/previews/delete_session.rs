use std::env;

use gpui::point;
use tako_protocol::arm::ArmId;
use tako_protocol::attach::ArmBusyData;
use tako_protocol::session::{
    GoneRepo, KeptBranch, SubmoduleCommits, UncommittedChangesData, UncommittedWorktree,
};
use tako_protocol::storage::RepoId;
use tako_protocol::terminal::{Terminal, TerminalsRunningData};
use tako_protocol::types::TerminalId;
use tako_protocol::worktree::GitFailedData;

use super::*;

const RUNNING_SESSION: &str = "flaky";

#[derive(Clone, Copy)]
pub(super) enum Shown {
    Menu { session: &'static str, y: f32 },
    AfterDelete,
    AfterConfirm(fn(&FakeTakod)),
    AfterAFailedSave(&'static str),
    WhileDeleting,
    Palette,
}

fn repo(name: &str) -> RepoId {
    RepoId(format!("github.com/example/{name}"))
}

fn info(session: &str, in_turn: bool) -> Value {
    let repos: Vec<Value> = ["sync-service", "web", "api"]
        .iter()
        .map(|name| json!({"repo": repo(name), "folder": sample_folder(name)}))
        .collect();
    json!({
        "session": session,
        "folders": [sample_folder("sync-service"), sample_folder("web")],
        "repos": repos,
        "mode": "ask",
        "model": null,
        "arms": [sample_arm("writer", "codex", in_turn)],
    })
}

fn takod_with(session: &str, in_turn: bool) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(method::SESSION_GET, info(session, in_turn));
    takod
}

fn work(name: &str, files: &[&str], more_files: u32, lines: (u32, u32)) -> UncommittedWorktree {
    UncommittedWorktree {
        worktree: Path::new("/worktrees").join(name),
        repo: repo(name),
        revision: 1,
        files: files.iter().map(|file| file.to_string()).collect(),
        more_files,
        added: lines.0,
        removed: lines.1,
        ignored: Vec::new(),
        more_ignored: 0,
        submodules: Vec::new(),
    }
}

fn would_lose(worktrees: Vec<UncommittedWorktree>, gone: Vec<GoneRepo>) -> Arc<FakeTakod> {
    let takod = takod_with(SAMPLE_SESSION, false);
    let lost = UncommittedChangesData {
        worktrees,
        gone,
        scratch: None,
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::uncommitted_changes(lost));
    takod
}

fn changes() -> [UncommittedWorktree; 3] {
    [
        work("api", &["routes/sync.ts"], 0, (6, 1)),
        work("sync-service", &["src/sync/client.ts"], 4, (74, 5)),
        work("web", &["src/components/SyncBanner.tsx"], 0, (12, 2)),
    ]
}

fn with_commits(work: UncommittedWorktree, path: &str, commits: u32) -> UncommittedWorktree {
    let submodules = vec![SubmoduleCommits {
        path: path.to_string(),
        commits,
    }];
    UncommittedWorktree { submodules, ..work }
}

fn with_changes() -> Arc<FakeTakod> {
    would_lose(changes().to_vec(), Vec::new())
}

fn with_submodule_commits() -> Arc<FakeTakod> {
    let clean = |name| work(name, &[], 0, (0, 0));
    would_lose(
        vec![
            with_commits(clean("sync-service"), "vendor/proto", 2),
            with_commits(clean("web"), "packages/icons", 1),
        ],
        Vec::new(),
    )
}

fn with_changes_and_submodule_commits() -> Arc<FakeTakod> {
    let [api, sync_service, web] = changes();
    would_lose(
        vec![
            api,
            with_commits(sync_service, "vendor/proto", 2),
            with_commits(web, "packages/icons", 1),
        ],
        Vec::new(),
    )
}

fn ignored(name: &str, first: &str, more_ignored: u32) -> UncommittedWorktree {
    UncommittedWorktree {
        ignored: vec![first.to_string()],
        more_ignored,
        ..work(name, &[], 0, (0, 0))
    }
}

fn with_ignored_files() -> Arc<FakeTakod> {
    would_lose(
        vec![
            ignored("sync-service", ".env", 0),
            ignored("web", ".env.local", 1),
        ],
        Vec::new(),
    )
}

fn gone_web() -> GoneRepo {
    let home = env::home_dir().unwrap_or_default();
    GoneRepo {
        repo: repo("web"),
        folder: home.join("code/web"),
    }
}

fn with_a_gone_folder() -> Arc<FakeTakod> {
    would_lose(Vec::new(), vec![gone_web()])
}

fn with_a_gone_folder_and_changes() -> Arc<FakeTakod> {
    would_lose(
        vec![
            work("api", &["routes/sync.ts"], 0, (6, 1)),
            work("sync-service", &["src/sync/client.ts"], 4, (74, 5)),
        ],
        vec![gone_web()],
    )
}

fn with_a_gone_folder_and_ignored_files() -> Arc<FakeTakod> {
    would_lose(
        vec![
            ignored("api", ".env.local", 1),
            ignored("sync-service", ".env", 0),
        ],
        vec![gone_web()],
    )
}

fn with_running_shells() -> Arc<FakeTakod> {
    let shell = |id: &str, folder: &str, title: &str| Terminal {
        terminal: TerminalId(id.to_string()),
        session: SessionId(SAMPLE_SESSION.to_string()),
        folder: sample_folder(folder),
        arm: None,
        title: title.to_string(),
        program: None,
        exit: None,
    };
    let takod = takod_with(SAMPLE_SESSION, false);
    let running = TerminalsRunningData {
        terminals: vec![
            shell("t1", "web", "npm run dev"),
            shell("t2", "sync-service", "pnpm test"),
        ],
        changes_committed: true,
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::terminals_running(running));
    takod
}

fn git_fails(takod: &FakeTakod) {
    let home = env::home_dir().unwrap_or_default();
    let worktree = home.join(".tako/worktrees/github.com/acme/sync-service/retry/writer-1");
    let failed = GitFailedData {
        command: Some(format!(
            "git worktree remove --force {}",
            worktree.display()
        )),
        exit: Some(255),
        output: format!(
            "error: failed to delete '{}': Directory not empty",
            worktree.display()
        ),
        repo: Some(repo("sync-service")),
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::git_failed(failed));
}

fn the_writer_works(takod: &FakeTakod) {
    let busy = ArmBusyData {
        arm: ArmId("writer".to_string()),
        attached: false,
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::arm_busy(busy));
}

fn with_a_kept_branch() -> Arc<FakeTakod> {
    let takod = takod_with(SAMPLE_SESSION, false);
    let kept = KeptBranch {
        repo: repo("sync-service"),
        branch: "tako/retry".to_string(),
        commits: 3,
    };
    takod.set_reply(method::SESSION_DELETE, json!({"kept_branches": [kept]}));
    takod
}

fn render_deleting(mode: ThemeMode, takod: Arc<FakeTakod>, shown: Shown) -> Picture {
    let mut cx = headless_app();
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
    cx.update(|cx| {
        window.update(cx, |workspace, window, cx| match shown {
            Shown::Menu { session, y } => {
                let session = SessionId(session.to_string());
                workspace.open_session_menu(session, point(px(151.), px(y)), window, cx)
            }
            Shown::AfterDelete
            | Shown::AfterConfirm(_)
            | Shown::AfterAFailedSave(_)
            | Shown::WhileDeleting => {
                workspace.delete_session(SessionId(SAMPLE_SESSION.to_string()), window, cx)
            }
            Shown::Palette => {
                workspace.toggle_palette(window, cx);
                if let Some(palette) = workspace.palette() {
                    palette.update(cx, |palette, cx| {
                        palette.type_text("delete session", window, cx)
                    });
                }
            }
        })
    })
    .expect("can't delete in the window");
    cx.run_until_parked();
    if let Shown::AfterAFailedSave(why) = shown {
        cx.update(|cx| {
            shell::connection(cx).update(cx, |connection, cx| {
                connection.fail_the_folder_save(SessionId(SAMPLE_SESSION.to_string()), why);
                cx.notify();
            });
        });
        cx.run_until_parked();
    }
    if let Shown::AfterConfirm(answer) = shown {
        answer(&takod);
    }
    if let Shown::AfterConfirm(_) | Shown::WhileDeleting = shown {
        cx.update(|cx| {
            window.update(cx, |workspace, window, cx| {
                let deleting = workspace.deleting().clone();
                deleting.update(cx, |delete, cx| delete.confirm(window, cx))
            })
        })
        .expect("can't confirm in the window");
    }
    if let Shown::AfterConfirm(_) = shown {
        cx.run_until_parked();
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

fn preview_deleting(name: &str, takod: fn() -> Arc<FakeTakod>, shown: Shown) {
    preview_beside(name, &format!("ship-a-feature/{name}.png"), takod, shown);
}

pub(super) fn preview_beside(
    name: &str,
    mockup: &str,
    takod: fn() -> Arc<FakeTakod>,
    shown: Shown,
) {
    let folder = output_folder();
    let light = render_deleting(ThemeMode::Light, takod(), shown);
    let dark = render_deleting(ThemeMode::Dark, takod(), shown);
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(mockup);
    if mockup.is_file() {
        write_png(
            &side_by_side(&read_png(&mockup), &half_size(&light)),
            &folder.join(format!("{name}-side-by-side.png")),
        );
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn session_menu_screens() {
    preview_deleting(
        "63-session-menu",
        || takod_with(SAMPLE_SESSION, false),
        Shown::Menu {
            session: SAMPLE_SESSION,
            y: 439.,
        },
    );
    preview_deleting(
        "67-session-menu-arm-working",
        || takod_with(RUNNING_SESSION, true),
        Shown::Menu {
            session: RUNNING_SESSION,
            y: 547.,
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn delete_question_screens() {
    preview_deleting("55-delete-session", with_changes, Shown::AfterDelete);
    preview_deleting(
        "64-delete-ignored-files",
        with_ignored_files,
        Shown::AfterDelete,
    );
    preview_deleting(
        "65-delete-folder-gone",
        with_a_gone_folder,
        Shown::AfterDelete,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn delete_question_screens_with_a_gone_folder_and_more() {
    preview_deleting(
        "85-delete-gone-and-changes",
        with_a_gone_folder_and_changes,
        Shown::AfterDelete,
    );
    preview_deleting(
        "100-delete-gone-and-ignored-files",
        with_a_gone_folder_and_ignored_files,
        Shown::AfterDelete,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn delete_question_screens_with_submodule_commits() {
    preview_deleting(
        "98-delete-submodule-commits",
        with_submodule_commits,
        Shown::AfterDelete,
    );
    preview_deleting(
        "99-delete-changes-and-submodules",
        with_changes_and_submodule_commits,
        Shown::AfterDelete,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn delete_question_screen_with_running_shells() {
    preview_beside(
        "73-delete-with-shells",
        "terminal/73-questions.png",
        with_running_shells,
        Shown::AfterDelete,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn failed_and_running_delete_screens() {
    preview_deleting(
        "95-delete-failed",
        with_changes,
        Shown::AfterConfirm(git_fails),
    );
    preview_deleting(
        "96-delete-failed-arm-working",
        with_changes,
        Shown::AfterConfirm(the_writer_works),
    );
    preview_deleting("97-deleting", with_changes, Shown::WhileDeleting);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn kept_branch_screen() {
    preview_deleting("66-kept-branch", with_a_kept_branch, Shown::AfterDelete);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_delete_screens() {
    preview_deleting(
        "palette-delete-session",
        || takod_with(SAMPLE_SESSION, false),
        Shown::Palette,
    );
    preview_deleting(
        "palette-delete-session-arm-working",
        || takod_with(SAMPLE_SESSION, true),
        Shown::Palette,
    );
}
