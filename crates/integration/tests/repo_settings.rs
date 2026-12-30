use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::git::{git, new_repo};
use tako_integration::{TestTakod, WAIT, next_notification_named};
use tako_protocol::repo_settings::{
    LearningDial, RepoSetting, RepoSettings, RepoSettingsSetParams,
};
use tako_protocol::storage::{FileError, RepoId, SettingsConflictData};
use tako_protocol::types::{ClientKind, Empty, InvalidParamsData};
use tako_protocol::{CallError, Client, code, method};

const REPO: &str = "github.com/acme/api";
const POLL: Duration = Duration::from_millis(20);
const COMMENTED: &str = "\
# Work
learning_dial: ship # until the release
git:
    host: github
";

struct Setup {
    takod: TestTakod,
    app: Client,
    repo: tempfile::TempDir,
}

fn setup() -> Setup {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    let repo = new_repo();
    let origin = format!("https://{REPO}.git");
    git(repo.path(), &["remote", "add", "origin", &origin]);
    app.open_session(vec![repo.path().to_path_buf()]).unwrap();
    wait_until(|| !app.list_repos().unwrap().repos.is_empty());
    Setup { takod, app, repo }
}

fn wait_until(is_done: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_done() {
        assert!(started.elapsed() < WAIT, "takod took too long");
        thread::sleep(POLL);
    }
}

impl Setup {
    fn file(&self, name: &str) -> PathBuf {
        self.takod.home().join("repos").join(REPO).join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let file = self.file(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file("settings.yaml")).unwrap_or_default()
    }

    fn settings(&self) -> RepoSettings {
        let mut repos = self.app.list_repo_settings().unwrap().repos;
        assert_eq!(repos.len(), 1);
        repos.remove(0)
    }

    fn set(&self, setting: RepoSetting, shown: Value) -> Result<Empty, CallError> {
        set_in(&self.app, REPO, setting, shown)
    }
}

fn set_in(
    app: &Client,
    repo: &str,
    setting: RepoSetting,
    shown: Value,
) -> Result<Empty, CallError> {
    app.set_repo_setting(&RepoSettingsSetParams {
        repo: RepoId(repo.to_string()),
        setting,
        shown,
    })
}

fn dial(dial: LearningDial) -> RepoSetting {
    RepoSetting::LearningDial(Some(dial))
}

fn default_loop(name: &str) -> RepoSetting {
    RepoSetting::DefaultLoop(Some(name.to_string()))
}

#[test]
fn a_repo_with_no_file_has_no_settings_of_its_own() {
    let settings = setup().settings();
    assert_eq!(settings.repo.0, REPO);
    assert_eq!(settings.learning_dial, Value::Null);
    assert_eq!(settings.default_loop, Value::Null);
    assert_eq!(settings.error, None);
}

#[test]
fn a_change_goes_in_the_repos_own_file() {
    let setup = setup();
    setup.set(dial(LearningDial::Learn), Value::Null).unwrap();
    setup.set(default_loop("feature"), Value::Null).unwrap();
    let settings = setup.settings();
    assert_eq!(settings.learning_dial, json!("learn"));
    assert_eq!(settings.default_loop, json!("feature"));
    let yours = setup.app.get_settings().unwrap().values;
    assert_eq!(yours.get("learning_dial"), None);
    assert!(setup.repo.path().join(".tako").symlink_metadata().is_err());
}

#[test]
fn a_change_keeps_comments_and_every_other_line() {
    let setup = setup();
    setup.write("settings.yaml", COMMENTED);
    setup.set(dial(LearningDial::Learn), json!("ship")).unwrap();
    let expected = COMMENTED.replace("learning_dial: ship", "learning_dial: learn");
    assert_eq!(setup.text(), expected);
}

#[test]
fn use_my_default_takes_only_that_line_out() {
    let setup = setup();
    setup.write("settings.yaml", COMMENTED);
    setup.set(default_loop("feature"), Value::Null).unwrap();
    let no_loop = RepoSetting::DefaultLoop(None);
    setup.set(no_loop, json!("feature")).unwrap();
    assert_eq!(setup.text(), COMMENTED);
    let no_dial = RepoSetting::LearningDial(None);
    setup.set(no_dial.clone(), json!("ship")).unwrap();
    assert_eq!(setup.text(), "# Work\ngit:\n    host: github\n");
    assert_eq!(setup.settings().learning_dial, Value::Null);
    setup.set(no_dial, Value::Null).unwrap();
}

#[test]
fn use_my_default_works_on_the_only_line_of_a_file() {
    let setup = setup();
    setup.write("settings.yaml", "learning_dial: ship\n");
    let no_dial = RepoSetting::LearningDial(None);
    setup.set(no_dial, json!("ship")).unwrap();
    let settings = setup.settings();
    assert_eq!(
        (settings.learning_dial, settings.error),
        (Value::Null, None)
    );
    setup.set(dial(LearningDial::Learn), Value::Null).unwrap();
    assert_eq!(setup.settings().learning_dial, json!("learn"));
}

#[test]
fn use_my_default_never_removes_a_change_you_made_in_the_file() {
    let setup = setup();
    setup.write("settings.yaml", COMMENTED);
    let refused = rpc_error(setup.set(RepoSetting::LearningDial(None), json!("learn")));
    assert_eq!(refused.code, code::SETTINGS_CONFLICT);
    assert_eq!(setup.text(), COMMENTED);
}

#[test]
fn a_repo_that_isnt_in_the_list_is_refused_and_gets_no_file() {
    let setup = setup();
    let plain = tempfile::tempdir().unwrap();
    let folders = vec![plain.path().to_path_buf()];
    setup.app.open_session(folders).unwrap();
    let repos = || setup.app.list_repos().unwrap().repos;
    wait_until(|| repos().iter().any(|listed| listed.repo.is_a_folder()));
    let is_a_folder = repos().into_iter().find(|listed| listed.repo.is_a_folder());
    let folder = is_a_folder.unwrap().repo.0;
    for repo in ["github.com/acme/web", "../agents", "", folder.as_str()] {
        let refused = set_in(&setup.app, repo, dial(LearningDial::Learn), Value::Null);
        assert_eq!(rpc_error(refused).code, code::NOT_FOUND, "{repo}");
        let rules = setup.app.kept_rules(&RepoId(repo.to_string()));
        assert_eq!(rpc_error(rules).code, code::NOT_FOUND, "{repo}");
    }
    let home = setup.takod.home();
    for path in [
        "repos/github.com/acme/web",
        "agents/settings.yaml",
        "repos/settings.yaml",
    ] {
        assert!(!home.join(path).exists(), "{path}");
    }
    assert_eq!(setup.app.list_repo_settings().unwrap().repos.len(), 1);
}

#[test]
fn a_value_or_a_setting_tako_doesnt_know_is_refused() {
    let setup = setup();
    setup.write("settings.yaml", COMMENTED);
    for (setting, value) in [
        ("learning_dial", json!("deep")),
        ("learning_dial", json!(3)),
        ("default_loop", json!(["feature"])),
        ("git", json!({"hooks": true})),
        (
            "language_servers",
            json!({"rust": {"run_in": "everywhere"}}),
        ),
    ] {
        let params = json!({"repo": REPO, "setting": setting, "value": value, "shown": "ship"});
        let refused: Result<Empty, CallError> =
            setup.app.call(method::REPO_SETTINGS_SET, Some(params));
        let error = rpc_error(refused);
        assert_eq!(error.code, code::INVALID_PARAMS, "{setting}: {value}");
        let field = error.data_as::<InvalidParamsData>().unwrap().field;
        assert_eq!(field, "value");
    }
    let missing = rpc_error(setup.set(default_loop("gone"), Value::Null));
    assert_eq!(missing.code, code::NOT_FOUND);
    assert_eq!(setup.text(), COMMENTED);
}

#[test]
fn a_loop_tako_cant_read_isnt_a_default() {
    let setup = setup();
    let loops = setup.takod.home().join("loops");
    fs::create_dir_all(&loops).unwrap();
    fs::write(loops.join("careful.yaml"), "stages: [\n").unwrap();
    let refused = rpc_error(setup.set(default_loop("careful"), Value::Null));
    assert_eq!(refused.code, code::NOT_FOUND);
    setup.set(default_loop("auto"), Value::Null).unwrap();
    assert_eq!(setup.settings().default_loop, json!("auto"));
}

#[test]
fn a_change_you_made_in_the_file_wins() {
    let setup = setup();
    setup.write("settings.yaml", COMMENTED);
    let refused = rpc_error(setup.set(dial(LearningDial::Learn), Value::Null));
    assert_eq!(refused.code, code::SETTINGS_CONFLICT);
    let conflict: SettingsConflictData = refused.data_as().unwrap();
    assert_eq!(conflict.file_value, json!("ship"));
    assert_eq!(setup.text(), COMMENTED);
}

#[test]
fn a_change_you_make_in_the_file_reaches_the_app() {
    let setup = setup();
    setup.write("settings.yaml", COMMENTED);
    next_notification_named(&setup.app, method::ARM_FILE_CHANGED);
    assert_eq!(setup.settings().learning_dial, json!("ship"));
}

#[test]
fn a_broken_file_says_where_and_stays_as_it_is() {
    let setup = setup();
    let broken = "learning_dial: learn\ngit: [\n";
    setup.write("settings.yaml", broken);
    let settings = setup.settings();
    assert_eq!(settings.learning_dial, Value::Null);
    let error = settings.error.unwrap();
    assert_eq!(error.path, setup.file("settings.yaml"));
    assert!(error.line.is_some());
    let refused = rpc_error(setup.set(dial(LearningDial::Ship), Value::Null));
    assert_eq!(refused.code, code::SETTINGS_BROKEN);
    let shown: FileError = refused.data_as().unwrap();
    assert_eq!(shown, error);
    assert_eq!(setup.text(), broken);
}

#[test]
fn business_knowledge_lists_its_rules_without_their_dates() {
    let setup = setup();
    let repo = RepoId(REPO.to_string());
    let none = setup.app.kept_rules(&repo).unwrap();
    assert_eq!(none.file, setup.file("knowledge.md"));
    assert!(none.rules.is_empty());
    setup.write(
        "knowledge.md",
        "# Mine\n\n- Free plans keep 30 days of history. (2026-12-28)\n- Pay in EUR (not USD)\n",
    );
    let kept = setup.app.kept_rules(&repo).unwrap();
    assert_eq!(
        kept.rules,
        [
            "Free plans keep 30 days of history.",
            "Pay in EUR (not USD)"
        ]
    );
}

#[test]
fn business_knowledge_you_cant_read_names_the_file() {
    let setup = setup();
    let file = setup.file("knowledge.md");
    fs::create_dir_all(&file).unwrap();
    let kept = setup.app.kept_rules(&RepoId(REPO.to_string())).unwrap();
    assert!(kept.rules.is_empty());
    assert_eq!(kept.error.unwrap().path, file);
}
