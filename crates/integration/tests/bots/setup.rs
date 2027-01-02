use std::fs;
use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tako_integration::TestTakod;
use tako_integration::arms::rpc_error;
use tako_protocol::agent::PermissionMode;
use tako_protocol::bot::setup::{
    BotAddParams, BotChange, BotPlace, BotSaveParams, BotSetFaceParams, NewTrigger, ReadsOthers,
};
use tako_protocol::bot::{Bot, BotContent, BotFields, BotId, BotTrigger, Face};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, InvalidParamsData};
use tako_protocol::{Client, code};
use tako_testkit::TempHome;

use super::{REPO, bot, repo_with_a_bot, trust, with_an_app_that_may, write};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n and its pixels";

fn start() -> (TestTakod, Client) {
    let takod = with_an_app_that_may(Arc::new(TempHome::new()));
    let app = takod.connect_as(ClientKind::App);
    (takod, app)
}

fn new(name: &str, place: BotPlace) -> BotAddParams {
    BotAddParams {
        name: name.to_string(),
        goal: "Look at new issues.\n\n- Label each one.".to_string(),
        trigger: NewTrigger::Webhook {
            events: vec!["issues".to_string()],
        },
        place,
    }
}

fn listed(app: &Client, id: &BotId) -> Bot {
    let mut bots = app.list_bots().unwrap().bots.into_iter();
    bots.find(|bot| bot.id == *id).unwrap()
}

fn fields(app: &Client, id: &BotId) -> BotFields {
    match listed(app, id).content {
        BotContent::Fields(fields) => *fields,
        BotContent::Error(error) => panic!("{}", error.message),
    }
}

fn save(app: &Client, id: &BotId, change: BotChange) -> BotSaveParams {
    BotSaveParams {
        bot: id.clone(),
        hash: fields(app, id).hash,
        change,
    }
}

#[test]
fn a_new_bot_of_yours_is_on_and_has_the_defaults() {
    let (takod, app) = start();
    let place = BotPlace::You {
        repo: Some("~/repos/api".to_string()),
    };

    let added = app.add_bot(&new("triage", place.clone())).unwrap().bot;

    assert!(listed(&app, &added).on);
    let shown = fields(&app, &added);
    assert_eq!(shown.goal, "Look at new issues.\n\n- Label each one.");
    assert_eq!(shown.repos, ["~/repos/api"]);
    assert_eq!(shown.mode, PermissionMode::Ask);
    assert!(shown.knowledge.library && !shown.knowledge.notes);
    assert_eq!(shown.reads_others, Some(ReadsOthers::ItsTrigger));
    assert!(takod.home().join("bots/triage.md").is_file());
    let taken = rpc_error(app.add_bot(&new("triage", place)));
    assert_eq!(taken.code, code::NAME_TAKEN);
}

#[test]
fn a_new_bot_says_which_field_is_wrong() {
    let (takod, app) = start();
    let yours = |repo: Option<&str>| BotPlace::You {
        repo: repo.map(str::to_string),
    };
    let wrong = [
        ("name", new("PR watcher", yours(None))),
        ("repo", new("triage", yours(Some("repos/api")))),
        (
            "goal",
            BotAddParams {
                goal: " \n".to_string(),
                ..new("triage", yours(None))
            },
        ),
        (
            "trigger",
            BotAddParams {
                trigger: NewTrigger::Cron {
                    cron: "0 9 * * 8".to_string(),
                },
                ..new("triage", yours(None))
            },
        ),
    ];
    for (field, wrong) in wrong {
        let error = rpc_error(app.add_bot(&wrong));
        let data: InvalidParamsData = error.data_as().unwrap();
        assert_eq!(data.field, field);
    }
    assert!(!takod.home().join("bots/triage.md").exists());
}

#[test]
fn a_bot_you_make_change_and_delete_in_a_repo_keeps_your_trust() {
    let (takod, app) = start();
    let repo = repo_with_a_bot(&app, "pr-watcher", "");
    trust(&app, repo.path());
    let folder = repo.path().to_path_buf();
    let bots = folder.join(".tako/bots");

    let added = app.add_bot(&new("triage", BotPlace::Repo { folder }));

    let triage = added.unwrap().bot;
    assert_eq!(triage.repo, Some(RepoId(REPO.to_string())));
    let other = BotId {
        name: "pr-watcher".to_string(),
        ..triage.clone()
    };
    assert!(listed(&app, &triage).on);
    assert!(!listed(&app, &other).on);

    let mode = save(&app, &triage, BotChange::Mode(PermissionMode::ReadOnly));
    app.save_bot(&mode).unwrap();
    let face = BotSetFaceParams {
        bot: triage.clone(),
        hash: fields(&app, &triage).hash,
        png: STANDARD.encode(PNG),
    };
    app.set_bot_face(&face).unwrap();

    let shown = fields(&app, &triage);
    assert_eq!(shown.mode, PermissionMode::ReadOnly);
    let Face::Image(image) = shown.face else {
        panic!("{:?}", shown.face);
    };
    assert_eq!(fs::read(&image).unwrap(), PNG);
    assert!(image.ends_with(".tako/bots/faces/triage.png"));
    assert!(listed(&app, &triage).on);
    assert_eq!(app.list_bots().unwrap().not_trusted, []);

    app.delete_bot(&triage).unwrap();

    assert!(!bots.join("triage.md").exists() && !image.exists());
    let after = app.list_bots().unwrap();
    assert_eq!(after.not_trusted, []);
    assert_eq!(after.bots.len(), 1);
    let settings = takod.home().join("repos").join(REPO).join("settings.yaml");
    let settings = fs::read_to_string(settings).unwrap_or_default();
    assert!(!settings.contains("triage"), "{settings}");
}

fn a_watcher(home: &Path) -> BotId {
    let text = bot("watcher", "# Only my pull requests\nmcp: [gmail]\n");
    write(&home.join("bots"), "watcher", &text);
    BotId {
        repo: None,
        name: "watcher".to_string(),
    }
}

#[test]
fn a_changed_setting_keeps_your_comments_and_a_newer_file_wins() {
    let (takod, app) = start();
    let watcher = a_watcher(takod.home());
    let path = takod.home().join("bots/watcher.md");
    let old = save(&app, &watcher, BotChange::Face(Face::Cat));

    let saved = app.save_bot(&old).unwrap();

    assert_eq!(fields(&app, &watcher).hash, saved.hash);
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(
        text,
        bot(
            "watcher",
            "# Only my pull requests\nmcp: [gmail]\nface: cat\n"
        )
    );
    let error = rpc_error(app.save_bot(&old));
    assert!(error.message.starts_with("watcher.md changed on disk"));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_bot_that_reads_text_from_others_cant_get_full_access() {
    let (takod, app) = start();
    let watcher = a_watcher(takod.home());
    let shown = fields(&app, &watcher);
    assert_eq!(shown.reads_others, Some(ReadsOthers::ItsMcpServers));
    let full = BotChange::Mode(PermissionMode::FullAccess);

    let error = rpc_error(app.save_bot(&save(&app, &watcher, full.clone())));

    assert!(error.message.contains("reads text from other people"));
    assert_eq!(fields(&app, &watcher), shown);
    let missing = || listed(&app, &watcher).missing_server;
    assert_eq!(missing().as_deref(), Some("gmail"));
    let alone = BotChange::Mcp(Vec::new());
    app.save_bot(&save(&app, &watcher, alone)).unwrap();
    app.save_bot(&save(&app, &watcher, full)).unwrap();
    assert_eq!(missing(), None);
    let hooked = BotChange::Trigger(NewTrigger::Webhook {
        events: vec!["issues".to_string()],
    });
    let error = rpc_error(app.save_bot(&save(&app, &watcher, hooked)));
    assert!(error.message.contains("reads text from other people"));
    assert_eq!(fields(&app, &watcher).trigger, BotTrigger::You);
}

#[test]
fn a_face_must_be_a_png() {
    let (takod, app) = start();
    let watcher = a_watcher(takod.home());
    let face = BotSetFaceParams {
        bot: watcher.clone(),
        hash: fields(&app, &watcher).hash,
        png: STANDARD.encode("GIF89a"),
    };
    let error = rpc_error(app.set_bot_face(&face));
    assert_eq!(error.message, "This image isn't a PNG.");
    assert_eq!(fields(&app, &watcher).face, Face::Initials);
}

#[test]
fn only_the_app_makes_changes_and_deletes_a_bot() {
    let takod = TestTakod::start();
    let watcher = a_watcher(takod.home());
    let cli = takod.connect_as(ClientKind::Cli);
    let change = save(&cli, &watcher, BotChange::Mode(PermissionMode::ReadOnly));
    let face = BotSetFaceParams {
        bot: watcher.clone(),
        hash: change.hash.clone(),
        png: STANDARD.encode(PNG),
    };
    let refused = [
        rpc_error(cli.add_bot(&new("triage", BotPlace::You { repo: None }))),
        rpc_error(cli.save_bot(&change)),
        rpc_error(cli.set_bot_face(&face)),
        rpc_error(cli.delete_bot(&watcher)),
    ];
    for error in refused {
        assert_eq!(error.code, code::ONLY_THE_APP);
    }
    assert_eq!(fields(&cli, &watcher).hash, change.hash);
}

#[test]
fn a_bot_in_a_repo_can_use_that_repos_mcp_servers() {
    let (takod, app) = start();
    let servers = |name: &str| format!(r#"{{"mcpServers": {{"{name}": {{"command": "true"}}}}}}"#);
    fs::write(takod.home().join("mcp.json"), servers("gmail")).unwrap();
    let repo = repo_with_a_bot(&app, "pr-watcher", "");
    fs::create_dir(repo.path().join(".agents")).unwrap();
    fs::write(repo.path().join(".agents/mcp.json"), servers("linear")).unwrap();
    trust(&app, repo.path());
    let in_the_repo = BotId {
        repo: Some(RepoId(REPO.to_string())),
        name: "pr-watcher".to_string(),
    };
    let yours = a_watcher(takod.home());
    let names = |bot: &BotId| {
        let servers = app.mcp_servers_of_bot(bot).unwrap().servers;
        Vec::from_iter(servers.into_iter().map(|server| server.name))
    };

    assert_eq!(names(&in_the_repo), ["gmail", "linear"]);
    assert_eq!(names(&yours), ["gmail"]);

    let gone = BotId {
        name: "nobody".to_string(),
        ..yours
    };
    assert_eq!(
        rpc_error(app.mcp_servers_of_bot(&gone)).code,
        code::NOT_FOUND
    );
}
