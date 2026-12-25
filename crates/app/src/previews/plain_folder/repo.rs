use tako_protocol::worktree::GitFailedData;

use super::*;

#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    files: fn() -> Value,
    can_redo: bool,
    list: fn() -> Value,
    clicks: usize,
    answers: fn(&FakeTakod),
}

fn row(path: &str, files: u32, bytes: u64, why_not: Option<&str>) -> Value {
    json!({"path": path, "files": files, "bytes": bytes, "why_not": why_not})
}

fn usual_rows() -> Vec<Value> {
    vec![
        row("src/", 4, 8_192, None),
        row("Cargo.toml", 1, 210, None),
        row(".env", 1, 40, Some("often_holds_secrets")),
        row("data/words.bin", 1, 12 * 1024 * 1024, Some("too_large")),
    ]
}

fn list(has_git: bool, rows: &[Value]) -> Value {
    json!({"has_git": has_git, "rows": rows, "revision": "one"})
}

fn usual() -> Value {
    list(false, &usual_rows())
}

fn no_files() -> Value {
    list(true, &[])
}

fn each_reason() -> Value {
    let mut rows = usual_rows();
    rows.extend([
        row("old/", 0, 0, Some("repo_of_its_own")),
        row("private.md", 0, 0, Some("cant_read")),
        row("target/", 0, 0, Some("made_by_tools")),
    ]);
    list(true, &rows)
}

fn no_change() -> Value {
    json!([])
}

fn nothing_new(_: &FakeTakod) {}

fn git_fails(takod: &FakeTakod, command: Option<&str>, output: &str) {
    let failed = GitFailedData {
        command: command.map(str::to_string),
        exit: Some(128),
        output: output.to_string(),
        repo: None,
    };
    takod.fail_with(method::REPO_MAKE, RpcError::git_failed(failed));
}

fn a_full_disk(takod: &FakeTakod) {
    git_fails(
        takod,
        Some("git write-tree"),
        "fatal: unable to write new index file: No space left on device",
    );
}

fn no_name(takod: &FakeTakod) {
    git_fails(
        takod,
        None,
        "Git doesn't know your name and email yet. Set them in a terminal, then try again:\ngit config --global user.name \"Your Name\"\ngit config --global user.email \"you@example.com\"",
    );
}

fn a_change(takod: &FakeTakod) {
    takod.fail_with(method::REPO_MAKE, RpcError::first_commit_changed("course"));
    let mut rows = usual_rows();
    rows.insert(2, row("notes.md", 1, 300, None));
    takod.set_reply(method::REPO_FIRST_COMMIT, list(false, &rows));
}

fn cant_load(takod: &FakeTakod) {
    let failed = GitFailedData {
        command: None,
        exit: None,
        output: "course holds too much to show here. Make the first commit in a terminal."
            .to_string(),
        repo: None,
    };
    takod.fail_with(method::REPO_FIRST_COMMIT, RpcError::git_failed(failed));
}

fn render(mode: ThemeMode, shot: Shot) -> Picture {
    let mut cx = headless_app();
    let mut course = changed_course(&(shot.files)(), &json!([]));
    course["can_redo"] = json!(shot.can_redo);
    course["can_be_a_repo"] = json!(true);
    let takod = course_with(&[course]);
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::REPO_FIRST_COMMIT, (shot.list)());
    let window = open_workspace(Arc::new(FakeConnector::new(takod.clone(), true)), &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Screen::session().selection, cx)
    });
    picture_of(&mut cx, window.into());
    for click in 0..shot.clicks {
        if click + 1 == shot.clicks {
            (shot.answers)(&takod);
        }
        change_workspace(window, &mut cx, |workspace, _, cx| {
            let pane = workspace.session_view().read(cx).side_pane().clone();
            let story = pane.read(cx).story().clone();
            story.update(cx, |story, cx| {
                if click == 0 {
                    story.ask_to_make_a_repo(&sample_folder("course"), cx);
                } else {
                    story.make_a_repo(cx);
                }
            });
        });
        cx.run_until_parked();
    }
    picture_of(&mut cx, window.into());
    picture_of(&mut cx, window.into())
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn make_it_a_repo() {
    let usual = Shot {
        name: "210-make-it-a-repo",
        files: one_changed_file,
        can_redo: false,
        list: usual,
        clicks: 1,
        answers: nothing_new,
    };
    let button = |name, can_redo, files| Shot {
        name,
        can_redo,
        files,
        clicks: 0,
        ..usual
    };
    let clicked = |name, clicks, answers| Shot {
        name,
        clicks,
        answers,
        ..usual
    };
    let shots = [
        usual,
        button("210-repo-button", false, one_changed_file),
        button("210-repo-button-with-redo", true, one_changed_file),
        button("210-repo-button-no-changes", true, no_change),
        Shot {
            name: "210-make-it-a-repo-each-reason",
            list: each_reason,
            ..usual
        },
        Shot {
            name: "210-make-it-a-repo-no-files",
            list: no_files,
            ..usual
        },
        clicked("210-make-it-a-repo-changed", 2, a_change),
        clicked("210-make-it-a-repo-failed", 2, a_full_disk),
        clicked("210-make-it-a-repo-no-name", 2, no_name),
        clicked("210-make-it-a-repo-cant-load", 1, cant_load),
    ];
    let folder = output_folder();
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(MOCKUP);
    let mockup = read_png(&mockup);
    for shot in shots {
        let light = render(ThemeMode::Light, shot);
        let dark = render(ThemeMode::Dark, shot);
        let file = |kind: &str| folder.join(format!("{}-{kind}.png", shot.name));
        write_png(&light, &file("light"));
        write_png(&dark, &file("dark"));
        write_png(
            &side_by_side(&mockup, &half_size(&light)),
            &file("side-by-side"),
        );
    }
}
