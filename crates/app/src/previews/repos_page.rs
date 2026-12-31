use tako_protocol::language_server::{
    Language, LanguageServerChoices, ProgramFile, RepoProgram, RunIn,
};
use tako_protocol::trust::{DiffLine, LineChange};

use super::*;
use crate::pages::Page;
use crate::repos_page::ReposPage;

const REPOS: &str = "repos-and-settings/9-repos.png";
const STATES: &str = "repos-and-settings/254-repos-states.png";
const SERVERS: &str = "repos-and-settings/92-repos-language-servers.png";
const SERVER_OFF: &str = "editor/183-language-server-repo-program.png";
const NARROW_LIST: &str = "repos-and-settings/255-repos-narrow-list.png";
const NARROW_REPO: &str = "repos-and-settings/256-repos-narrow-repo.png";
const SYNC: &str = "github.com/acme/sync-service";
const NARROW: f32 = 900.;
const NARROW_HEIGHT: f32 = 780.;
const KNOWLEDGE: &str = "/Users/example/.tako/repos/github.com/acme/sync-service/knowledge.md";

type Change = fn(&mut ReposPage, &mut Window, &mut Context<ReposPage>);

struct Look {
    name: &'static str,
    mockup: &'static str,
    size: (f32, f32),
    repos: Value,
    settings: Option<Value>,
    rules: Value,
    set_fails: bool,
    servers: Vec<(LanguageServerChoices, u32)>,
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

fn no_remote() -> Value {
    let mut repos = repos();
    repos["repos"][0] = json!({"repo": "local/9f2c4e1", "folders": [sample_folder("scripts")]});
    repos["last_used"][sample_folder("scripts").display().to_string()] = json!(9);
    repos
}

fn no_remote_settings() -> Value {
    let mut settings = settings();
    settings["repos"][0] = json!({
        "repo": "local/9f2c4e1", "learning_dial": null, "default_loop": null, "error": null,
    });
    settings
}

fn unknown_dial() -> Value {
    let mut settings = settings();
    settings["repos"][0]["learning_dial"] = json!("deep");
    settings["repos"][0]["default_loop"] = json!(null);
    settings
}

fn rules() -> Value {
    json!({
        "file": KNOWLEDGE,
        "rules": [
            "A note belongs to one account. Never share a note across accounts.",
            "Free plans keep 30 days of history.",
            "Deleted notes stay 7 days, then go for good.",
            "Sync never deletes on the server without a tombstone.",
        ],
        "error": null,
    })
}

fn rules_you_cant_read() -> Value {
    json!({"file": KNOWLEDGE, "rules": [], "error": {
        "path": KNOWLEDGE, "line": null, "column": null, "message": "Permission denied",
    }})
}

fn program_file(path: &str, lines: &[(LineChange, &str)], program: Option<&str>) -> ProgramFile {
    let lines = lines.iter().map(|(change, text)| DiffLine {
        change: *change,
        text: text.to_string(),
    });
    let programs = program.into_iter().map(|name| RepoProgram {
        name: name.to_string(),
        is_known: true,
    });
    ProgramFile {
        path: path.into(),
        diff: lines.collect(),
        problem: None,
        repo_programs: programs.collect(),
    }
}

fn toolchain() -> ProgramFile {
    let lines = [
        (LineChange::Same, "[toolchain]"),
        (LineChange::Same, "channel = \"1.92.0\""),
    ];
    program_file("native/rust-toolchain.toml", &lines, None)
}

fn config(wrapper: LineChange, program: &str, is_the_repos: bool) -> ProgramFile {
    let wrapper_line = format!("rustc-wrapper = \"{program}\"");
    let lines = [
        (LineChange::Same, "[build]"),
        (wrapper, wrapper_line.as_str()),
    ];
    program_file(
        "native/.cargo/config.toml",
        &lines,
        is_the_repos.then_some(program),
    )
}

fn server(language: Language, run_in: RunIn, files: Vec<ProgramFile>) -> LanguageServerChoices {
    LanguageServerChoices {
        language,
        has_repo: true,
        run_in: Some(run_in),
        repo_code: Some(RunIn::Off),
        digest: "one".to_string(),
        program_files: files,
    }
}

fn with_rust(config: ProgramFile, accepted_files: u32) -> Vec<(LanguageServerChoices, u32)> {
    let rust = vec![toolchain(), config];
    vec![
        (server(Language::Typescript, RunIn::Off, Vec::new()), 0),
        (
            server(Language::Rust, RunIn::Everywhere, rust),
            accepted_files,
        ),
    ]
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::REPO_LIST, look.repos.clone());
    match &look.settings {
        Some(settings) => takod.set_reply(method::REPO_SETTINGS_LIST, settings.clone()),
        None => {
            let error = tako_protocol::RpcError::internal("takod gave no answer.");
            takod.fail_with(method::REPO_SETTINGS_LIST, error);
        }
    }
    takod.set_reply(method::BUSINESS_KNOWLEDGE_LIST, look.rules.clone());
    if look.set_fails {
        let error = tako_protocol::RpcError::internal("No space left on device");
        takod.fail_with(method::REPO_SETTINGS_SET, error);
    }
    for (choices, accepted_files) in &look.servers {
        takod.set_server_in_a_repo(choices.clone(), *accepted_files);
    }
    if look.set_fails {
        let error = tako_protocol::RpcError::internal("No space left on device");
        takod.fail_with(method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO, error);
    }
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace_of(look.size.0, look.size.1, connector, &mut cx);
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
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn look(name: &'static str) -> Look {
    Look {
        name,
        mockup: REPOS,
        size: (SCREEN_WIDTH, SCREEN_HEIGHT),
        repos: repos(),
        settings: Some(settings()),
        rules: rules(),
        set_fails: false,
        servers: Vec::new(),
        change: |_, _, _| {},
    }
}

fn does(name: &'static str, change: Change) -> Look {
    Look {
        mockup: STATES,
        change,
        ..look(name)
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repos_page_screens() {
    preview(&look("9-repos"));
    preview(&Look {
        change: |page, window, cx| page.do_in_a_preview("dial menu", window, cx),
        ..look("9-repos-dial-menu")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repos_page_language_servers() {
    let servers = |name, change| Look {
        mockup: SERVERS,
        servers: with_rust(config(LineChange::Same, "sccache", false), 2),
        change,
        ..look(name)
    };
    preview(&servers("92-repos-language-servers", |page, window, cx| {
        page.do_in_a_preview("code menu", window, cx)
    }));
    preview(&servers("92-repos-program-files", |page, window, cx| {
        page.do_in_a_preview("program files", window, cx)
    }));
    preview(&Look {
        set_fails: true,
        ..servers("92-repos-choice-not-saved", |page, window, cx| {
            page.do_in_a_preview("program files", window, cx);
            page.do_in_a_preview("save the card", window, cx);
        })
    });
    preview(&Look {
        mockup: SERVER_OFF,
        servers: with_rust(config(LineChange::Same, "tools/rustc.sh", true), 2),
        ..servers("183-repos-server-off", |_, _, _| {})
    });
    preview(&Look {
        servers: with_rust(config(LineChange::Added, "sccache", false), 1),
        ..servers("92-repos-file-changed", |_, _, _| {})
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repos_page_narrow_screens() {
    let size = (NARROW, NARROW_HEIGHT);
    preview(&Look {
        mockup: NARROW_LIST,
        size,
        ..look("255-repos-narrow-list")
    });
    preview(&Look {
        mockup: NARROW_REPO,
        size,
        change: |page, window, cx| page.do_in_a_preview("open a repo", window, cx),
        ..look("256-repos-narrow-repo")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repos_page_empty_screens() {
    preview(&does("254-repos-no-match", |page, window, cx| {
        page.do_in_a_preview("search with no match", window, cx)
    }));
    preview(&does("254-repos-filter-hides", |page, window, cx| {
        page.do_in_a_preview("only learn", window, cx)
    }));
    preview(&Look {
        repos: json!({"repos": [], "last_used": {}}),
        ..does("254-repos-none-yet", |_, _, _| {})
    });
    preview(&Look {
        repos: no_remote(),
        settings: Some(no_remote_settings()),
        rules: json!({"file": KNOWLEDGE, "rules": [], "error": null}),
        ..does("254-repos-no-remote", |_, _, _| {})
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repos_page_trouble_screens() {
    preview(&Look {
        settings: Some(broken()),
        ..does("254-repos-broken-file", |_, _, _| {})
    });
    preview(&Look {
        settings: Some(unknown_dial()),
        ..does("254-repos-unknown-dial", |_, _, _| {})
    });
    preview(&Look {
        rules: rules_you_cant_read(),
        ..does("254-repos-unreadable-rules", |_, _, _| {})
    });
    preview(&Look {
        settings: None,
        ..does("254-repos-cant-list", |_, _, _| {})
    });
    preview(&Look {
        set_fails: true,
        ..does("254-repos-not-saved", |page, window, cx| {
            page.do_in_a_preview("pick learn", window, cx)
        })
    });
}
