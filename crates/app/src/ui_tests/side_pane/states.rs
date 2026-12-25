use tako_protocol::code;
use tako_protocol::worktree::GitFailedData;

use super::*;

const GIT_SAYS: &str = "fatal: unable to read tree 8f3c1a2e";

fn git_failed() -> RpcError {
    RpcError::git_failed(GitFailedData {
        command: Some("git cat-file".to_string()),
        repo: None,
        exit: Some(128),
        output: format!("{GIT_SAYS}\n"),
    })
}

fn patch(patch: &str) -> FileDiff {
    FileDiff {
        patch: patch.to_string(),
        revision: 1,
        ..FileDiff::default()
    }
}

fn no_text(reason: NoText) -> FileDiff {
    FileDiff {
        no_text: Some(reason),
        revision: 1,
        ..FileDiff::default()
    }
}

fn no_lines(why: &str) -> Option<Body> {
    Some(Body::NoLines(why.to_string().into()))
}

fn gone_worktree(folder: &str) -> Value {
    let mut gone = worktree(folder, "writer", &[]);
    gone["watching"] = json!("gone");
    gone
}

fn with_a_failed_diff(cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(&[worktree(
        API,
        "reader",
        &[change("a.ts", 2), change("b.ts", 3)],
    )]);
    takod.fail_diff(Path::new(API), "a.ts", git_failed());
    takod.set_diff(Path::new(API), "b.ts", diff(3, 1));
    open(takod, cx)
}

#[gpui::test]
fn a_file_with_no_lines_says_why(cx: &mut TestAppContext) {
    let mut listed = worktree(
        API,
        "reader",
        &[
            change("batches.json", 12_480),
            change("logo.png", 0),
            change("moved.ts", 0),
            change("proto", 0),
            change("seed.sh", 0),
            change("video.mp4", 0),
        ],
    );
    listed["files"][1]["removed"] = json!(0);
    listed["files"][2]["old_path"] = json!("wait.ts");
    let takod = takod_with(&[listed]);
    for (path, diff) in [
        ("batches.json", no_text(NoText::TooBig)),
        ("logo.png", no_text(NoText::Binary)),
        (
            "moved.ts",
            patch("rename from wait.ts\nrename to moved.ts\n"),
        ),
        ("proto", no_text(NoText::Submodule)),
        ("seed.sh", patch("old mode 100644\nnew mode 100755\n")),
        ("video.mp4", no_text(NoText::Filtered)),
    ] {
        takod.set_diff(Path::new(API), path, diff);
    }
    let harness = open(takod, cx);
    for (path, why, shown_note) in [
        ("logo.png", "Binary file", None),
        ("moved.ts", "Renamed from wait.ts. No lines changed.", None),
        (
            "proto",
            "Submodule. Its files are in a repo of their own.",
            None,
        ),
        (
            "seed.sh",
            "Mode changed from 644 to 755. No lines changed.",
            None,
        ),
        (
            "video.mp4",
            "Not shown. A git filter, like Git LFS, changes this file.",
            None,
        ),
    ] {
        assert_eq!(body(&harness, &format!("{API}/{path}"), cx), no_lines(why));
        assert_eq!(note(&harness, API, path, cx), shown_note, "{path}");
    }
    let too_big = format!("{API}/batches.json");
    assert_eq!(body(&harness, &too_big, cx), Some(Body::TooBig));
    assert_eq!(note(&harness, API, "batches.json", cx), counts(12_480, 1));
    assert_eq!(read_files(&harness).len(), 6);
}

#[gpui::test]
fn lines_that_git_counts_and_tako_cant_show_keep_their_counts(cx: &mut TestAppContext) {
    let files = ["fr.txt", "build.bat", "batch.dat"];
    let takod = takod_with(&[worktree(API, "reader", &files.map(|path| change(path, 4)))]);
    let with_no_lines = |why| FileDiff {
        no_lines: Some(why),
        ..patch("")
    };
    let shown = [
        with_no_lines(NoLines::NotUtf8),
        with_no_lines(NoLines::LineEndings),
        no_text(NoText::Binary),
    ];
    for (path, diff) in files.iter().zip(shown) {
        takod.set_diff(Path::new(API), path, diff);
    }
    let harness = open(takod, cx);
    let whys = [
        "The file isn't UTF-8 text.",
        "Only the line endings changed.",
        "Binary file",
    ];
    for (path, why) in files.iter().zip(whys) {
        assert_eq!(body(&harness, &format!("{API}/{path}"), cx), no_lines(why));
        assert_eq!(note(&harness, API, path, cx), counts(4, 1), "{path}");
    }
}

#[gpui::test]
fn a_file_loads_until_its_diff_is_here(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(API, "reader", &[change("a.ts", 2)])]);
    takod.close_on_diff(Path::new(API), "a.ts");
    let harness = open(takod, cx);
    assert_eq!(body(&harness, "/w/api/a.ts", cx), Some(Body::Loading));
    assert_eq!(note(&harness, API, "a.ts", cx), counts(2, 1));
}

#[gpui::test]
fn a_diff_that_fails_shows_what_git_says_and_the_others_still_show(cx: &mut TestAppContext) {
    let harness = with_a_failed_diff(cx);
    assert_eq!(
        body(&harness, "/w/api/a.ts", cx),
        Some(Body::Failed(GIT_SAYS.into()))
    );
    assert_eq!(note(&harness, API, "a.ts", cx), counts(2, 1));
    assert_eq!(body(&harness, "/w/api/b.ts", cx), None);
    assert_eq!(added_lines(&harness, 1, cx), 3);
    assert_eq!(read_files(&harness).len(), 2);
}

#[gpui::test]
fn try_again_loads_the_diff_again(cx: &mut TestAppContext) {
    let harness = with_a_failed_diff(cx);
    harness.takod.set_diff(Path::new(API), "a.ts", diff(2, 1));
    harness.click("try-again-/w/api/a.ts", cx);
    assert_eq!(
        read_files_a_to_z(&harness),
        ["/w/api/a.ts", "/w/api/a.ts", "/w/api/b.ts"]
    );
    assert_eq!(body(&harness, "/w/api/a.ts", cx), None);
    assert_eq!(added_lines(&harness, 0, cx), 2);
}

#[gpui::test]
fn ask_an_agent_sends_the_file_and_what_git_says(cx: &mut TestAppContext) {
    let harness = with_a_failed_diff(cx);
    harness.click("ask-an-agent", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["source"],
        json!({"kind": "worktree", "session": "api", "worktree": API, "path": "a.ts"})
    );
    assert_eq!(sent[0]["shown"]["message"], "tako couldn't load this diff");
    assert_eq!(sent[0]["shown"]["output"], GIT_SAYS);
}

#[gpui::test]
fn an_ask_that_fails_says_why_in_the_band(cx: &mut TestAppContext) {
    let harness = with_a_failed_diff(cx);
    let band = |cx: &mut TestAppContext| {
        bounds(&harness, "file-/w/api/b.ts", cx).top()
            - bounds(&harness, "file-/w/api/a.ts", cx).bottom()
    };
    let before = band(cx);
    harness.takod.fail_with(
        method::ERROR_ASK,
        RpcError::new(code::INTERNAL_ERROR, "The disk is full."),
    );
    harness.click("ask-an-agent", cx);
    assert!(band(cx) > before);
    harness.click("try-again-/w/api/a.ts", cx);
    assert_eq!(band(cx), before);
}

#[gpui::test]
fn a_gone_worktree_says_so_and_the_other_files_still_show(cx: &mut TestAppContext) {
    let takod = takod_with(&[
        gone_worktree(API),
        worktree(WEB, "reader", &[change("a.ts", 4)]),
    ]);
    takod.set_diff(Path::new(WEB), "a.ts", diff(4, 1));
    let harness = open(takod, cx);
    assert_eq!(
        body(&harness, API, cx),
        Some(Body::Gone { is_plain: false })
    );
    let gone = bounds(&harness, "file-/w/api", cx);
    let file = bounds(&harness, "file-/w/web/a.ts", cx);
    assert!(gone.bottom() < file.top());
    assert_eq!(shown_counts(&harness, cx), "+4 −1");
    assert_eq!(shown_file_count(&harness, cx).as_deref(), Some("1"));
    assert_eq!(read_files(&harness), ["/w/web/a.ts"]);

    harness.click("ask-an-agent", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(
        sent[0]["source"],
        json!({"kind": "worktree", "session": "api", "worktree": API, "path": null})
    );
    assert_eq!(sent[0]["shown"]["message"], "The worktree is gone.");
}

#[gpui::test]
fn a_worktree_that_goes_away_shows_at_once(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(API, "writer", &[change("a.ts", 2)])]);
    takod.set_diff(Path::new(API), "a.ts", diff(2, 1));
    let harness = open(takod, cx);
    let mut gone = gone_worktree(API);
    gone["revision"] = json!(2);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(gone));
    cx.run_until_parked();
    assert_eq!(
        body(&harness, API, cx),
        Some(Body::Gone { is_plain: false })
    );
    assert_eq!(shown_counts(&harness, cx), "");
    assert_eq!(shown_file_count(&harness, cx), None);
}

#[gpui::test]
fn the_files_tab_counts_every_file_and_says_when_the_list_is_cut(cx: &mut TestAppContext) {
    let mut long = worktree(API, "reader", &[change("a.ts", 2), change("b.ts", 3)]);
    long["more_files"] = json!(8_209);
    let takod = takod_with(&[long, worktree(WEB, "reader", &[change("c.ts", 1)])]);
    let harness = open(takod, cx);
    assert_eq!(shown_file_count(&harness, cx).as_deref(), Some("8,212"));
    assert_eq!(shown_counts(&harness, cx), "");
    harness.click("files-tab", cx);
    let tabs = bounds(&harness, "files-tab", cx);
    let too_many = bounds(&harness, "too-many-github.com/acme/api", cx);
    let first = bounds(&harness, "file-row-/w/api/a.ts", cx);
    let second = bounds(&harness, "file-row-/w/api/b.ts", cx);
    let other_repo = bounds(&harness, "file-row-/w/web/c.ts", cx);
    assert!(tabs.bottom() <= too_many.top());
    assert_eq!(first.top() - too_many.bottom(), px(4.));
    assert_eq!(second.top(), first.bottom());
    assert_eq!(other_repo.top(), second.bottom());
}
