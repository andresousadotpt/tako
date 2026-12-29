use super::*;
use crate::pages::Page;
use crate::repos_page::ReposPage;

const REPOS: &str = "repos-and-settings/9-repos.png";
const SYNC: &str = "github.com/acme/sync-service";
const NARROW: f32 = 1164.;

type Change = fn(&mut ReposPage, &mut Window, &mut Context<ReposPage>);

struct Look {
    name: &'static str,
    width: f32,
    settings: Value,
    set_fails: bool,
    change: Change,
}

fn own(name: &str, dial: Value, default_loop: Value) -> Value {
    json!({
        "repo": format!("github.com/acme/{name}"), "learning_dial": dial,
        "default_loop": default_loop, "error": null,
    })
}

fn settings() -> Value {
    json!({"repos": [
        own("sync-service", json!("balanced"), json!("feature")),
        own("web", json!("learn"), json!(null)),
        own("api", json!("ship"), json!(null)),
        own("infra", json!("ship"), json!(null)),
    ]})
}

fn broken() -> Value {
    let mut settings = settings();
    settings["repos"][0]["learning_dial"] = json!(null);
    settings["repos"][0]["error"] = json!({
        "path": "/Users/example/.tako/repos/github.com/acme/sync-service/settings.yaml",
        "line": 4, "column": null, "message": "a tab can't start a line",
    });
    settings
}

fn repos() -> Value {
    let sync = sample_folder("sync-service");
    let hotfix = sample_folder("sync-service-hotfix");
    let (web, api, infra) = (
        sample_folder("web"),
        sample_folder("api"),
        sample_folder("infra"),
    );
    json!({
        "repos": [
            {"repo": SYNC, "folders": [sync, hotfix]},
            {"repo": "github.com/acme/web", "folders": [web]},
            {"repo": "github.com/acme/api", "folders": [api]},
            {"repo": "github.com/acme/infra", "folders": [infra]},
        ],
        "last_used": {
            (sync.display().to_string()): 4, (web.display().to_string()): 3,
            (api.display().to_string()): 2, (infra.display().to_string()): 1,
        },
    })
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::REPO_LIST, repos());
    takod.set_reply(method::REPO_SETTINGS_LIST, look.settings.clone());
    takod.set_reply(
        method::BUSINESS_KNOWLEDGE_LIST,
        json!({
            "file": "/Users/example/.tako/repos/github.com/acme/sync-service/knowledge.md",
            "rules": [
                "A note belongs to one account. Never share a note across accounts.",
                "Free plans keep 30 days of history.",
                "Deleted notes stay 7 days, then go for good.",
                "Sync never deletes on the server without a tombstone.",
            ],
        }),
    );
    if look.set_fails {
        let error = tako_protocol::RpcError::internal("No space left on device");
        takod.fail_with(method::REPO_SETTINGS_SET, error);
    }
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace_of(look.width, SCREEN_HEIGHT, connector, &mut cx);
    let change = look.change;
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::Repos), cx);
    });
    change_workspace(window, &mut cx, move |workspace, window, cx| {
        workspace
            .repos_page()
            .clone()
            .update(cx, |page, cx| change(page, window, cx));
    });
    picture_of(&mut cx, window.into())
}

fn preview(look: &Look) {
    let light = render_look(ThemeMode::Light, look);
    let dark = render_look(ThemeMode::Dark, look);
    write_pictures(look.name, REPOS, &light, &dark, &output_folder());
}

fn look(name: &'static str) -> Look {
    Look {
        name,
        width: SCREEN_WIDTH,
        settings: settings(),
        set_fails: false,
        change: |_, _, _| {},
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repos_page_screens() {
    preview(&look("9-repos"));
    preview(&Look {
        width: NARROW,
        ..look("9-repos-narrow")
    });
    preview(&Look {
        change: |page, window, cx| page.do_in_a_preview("dial menu", window, cx),
        ..look("9-repos-dial-menu")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repos_page_trouble_screens() {
    preview(&Look {
        settings: broken(),
        ..look("9-repos-broken-file")
    });
    preview(&Look {
        set_fails: true,
        change: |page, window, cx| page.do_in_a_preview("pick learn", window, cx),
        ..look("9-repos-not-saved")
    });
}
