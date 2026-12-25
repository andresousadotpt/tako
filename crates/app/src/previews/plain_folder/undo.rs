use tako_protocol::folder::{NotPutBack, PutBack, WhyNotPutBack, YourChangesData};

use super::*;
use crate::folder_undo::Asked;

const ERRORS: &str = "src/errors.rs";

#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    takod: fn() -> Arc<FakeTakod>,
    click: Option<Click>,
}

#[derive(Clone, Copy)]
struct Click {
    path: Option<&'static str>,
    answers: fn(&FakeTakod),
}

fn can_redo(files: &Value) -> Arc<FakeTakod> {
    let mut course = changed_course(files, &json!([]));
    course["can_redo"] = json!(true);
    course_with(&[course])
}

fn everything_undone() -> Arc<FakeTakod> {
    can_redo(&json!([]))
}

fn one_file_undone() -> Arc<FakeTakod> {
    can_redo(&one_changed_file())
}

fn an_arm_works() -> Arc<FakeTakod> {
    let takod = since_the_arm_started();
    let course = sample_folder("course");
    let session = json!({
        "session": SAMPLE_SESSION,
        "folders": [course],
        "repos": [{"repo": FOLDER_ID, "folder": course}],
        "mode": "ask",
        "only_reads": null,
        "model": null,
        "arms": [arm_in(&course, "writer-1", "ask")],
    });
    takod.set_reply(method::SESSION_GET, session);
    takod
}

fn you_changed(takod: &FakeTakod, files: &[&str], more_files: u32) {
    let yours = RpcError::undo_loses_your_changes(YourChangesData {
        files: files.iter().map(ToString::to_string).collect(),
        more_files,
        after: Some(ArmId("writer-1".to_string())),
        revision: Some("8f3c1a2e".to_string()),
    });
    takod.fail_with(method::FOLDER_UNDO, yours);
}

fn you_changed_one(takod: &FakeTakod) {
    you_changed(takod, &[LIFETIMES], 0);
}

fn you_changed_many(takod: &FakeTakod) {
    you_changed(takod, &[LIFETIMES, ERRORS, "README.md"], 12);
}

fn some_stay(takod: &FakeTakod) {
    let done = PutBack {
        not_put_back: vec![
            NotPutBack {
                path: LIFETIMES.to_string(),
                why: WhyNotPutBack::ChangedAgain,
            },
            NotPutBack {
                path: ERRORS.to_string(),
                why: WhyNotPutBack::NoCopy,
            },
        ],
        ..PutBack::default()
    };
    takod.set_reply(method::FOLDER_UNDO, json!(done));
}

fn render(mode: ThemeMode, shot: Shot) -> Picture {
    let mut cx = headless_app();
    let takod = (shot.takod)();
    takod.set_settings_file(appearance_setting(mode));
    let window = open_workspace(Arc::new(FakeConnector::new(takod.clone(), true)), &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Screen::session().selection, cx)
    });
    picture_of(&mut cx, window.into());
    if let Some(click) = shot.click {
        (click.answers)(&takod);
        let asked = Asked {
            folder: sample_folder("course"),
            path: click.path.map(str::to_string),
        };
        change_workspace(window, &mut cx, |workspace, _, cx| {
            let pane = workspace.session_view().read(cx).side_pane().clone();
            let story = pane.read(cx).story().clone();
            story.update(cx, |story, cx| story.undo(asked, cx));
        });
    }
    picture_of(&mut cx, window.into());
    cx.run_until_parked();
    picture_of(&mut cx, window.into())
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn undo_in_a_plain_folder() {
    let still = |name, takod| Shot {
        name,
        takod,
        click: None,
    };
    let clicked = |name, path, answers| Shot {
        name,
        takod: since_the_arm_started,
        click: Some(Click { path, answers }),
    };
    let shots = [
        still("210-after-undo-all", everything_undone),
        still("210-after-one-undo", one_file_undone),
        still("210-undo-waits", an_arm_works),
        clicked("210-you-changed-a-file", Some(LIFETIMES), you_changed_one),
        clicked("210-you-changed-many-files", None, you_changed_many),
        clicked("210-not-put-back", None, some_stay),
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
