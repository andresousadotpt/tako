use std::fs;
use std::path::{Path, PathBuf};

use tako_integration::TestTakod;
use tako_integration::git::{git, repo_with_readme};
use tako_protocol::git_host::{
    GitHostCheckResult, GitHostSetParams, HostNotReadyData, HostType, NotReadyReason,
};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, Client, RpcError, code};
use tako_testkit::fake_cli::FakeCli;

const FAKE_CLI: &str = env!("CARGO_BIN_EXE_fake-cli");
const ORIGIN: (&str, &str) = ("origin", "https://github.com/sam/api.git");
const UPSTREAM: (&str, &str) = ("upstream", "git@github.com:acme/api.git");
const SELF_HOSTED: (&str, &str) = ("origin", "https://git.example.com/acme/api.git");

struct Setup {
    takod: TestTakod,
    client: Client,
    repo: tempfile::TempDir,
    _gh: FakeCli,
}

fn start(gh_fixture: &str, remotes: &[(&str, &str)]) -> Setup {
    let gh = FakeCli::new(Path::new(FAKE_CLI), "gh", &[gh_fixture]);
    let takod = TestTakod::start_with(|config| config.gh = gh.program());
    let repo = repo_with_readme("first");
    for (name, url) in remotes {
        git(repo.path(), &["remote", "add", name, url]);
    }
    Setup {
        client: takod.connect_as(ClientKind::Test),
        takod,
        repo,
        _gh: gh,
    }
}

fn rpc_error<T: std::fmt::Debug>(result: Result<T, CallError>) -> RpcError {
    match result.unwrap_err() {
        CallError::Rpc(error) => error,
        other => panic!("not an RPC error: {other:?}"),
    }
}

impl Setup {
    fn folder(&self) -> PathBuf {
        self.repo.path().to_path_buf()
    }

    fn check(&self) -> Result<GitHostCheckResult, CallError> {
        self.client.check_git_host(self.folder())
    }

    fn not_ready(&self) -> (String, HostNotReadyData) {
        let error = rpc_error(self.check());
        assert_eq!(error.code, code::HOST_NOT_READY);
        let data = error.data_as::<HostNotReadyData>().unwrap();
        (error.message, data)
    }

    fn set(&self, host_type: Option<HostType>, base: Option<&str>) -> Result<(), CallError> {
        let params = GitHostSetParams {
            folder: self.folder(),
            host_type,
            base_remote: base.map(str::to_string),
        };
        self.client.set_git_host(&params).map(drop)
    }
}

#[test]
fn a_fork_is_checked_on_its_upstream() {
    let setup = start("sign-in", &[ORIGIN, UPSTREAM]);
    let expected = GitHostCheckResult {
        host: "github.com".to_string(),
        host_type: HostType::Github,
        project: "acme/api".to_string(),
        base_remote: "upstream".to_string(),
        remotes: vec!["origin".to_string(), "upstream".to_string()],
        cli: "gh".to_string(),
        account: Some("sam".to_string()),
        token_in_plain_text: false,
    };
    assert_eq!(setup.check().unwrap(), expected);
}

#[test]
fn a_token_in_a_plain_text_file_is_reported() {
    let setup = start("sign-in-plain-text", &[ORIGIN]);
    assert!(setup.check().unwrap().token_in_plain_text);
}

#[test]
fn the_base_remote_you_set_wins() {
    let setup = start("sign-in", &[ORIGIN, UPSTREAM]);
    setup.set(None, Some("origin")).unwrap();
    assert_eq!(setup.check().unwrap().project, "sam/api");
    let file = setup
        .takod
        .home()
        .join("repos/github.com/sam/api/settings.yaml");
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        "git:\n  base_remote: origin\n"
    );
}

#[test]
fn an_unknown_remote_cant_be_the_base() {
    let setup = start("sign-in", &[ORIGIN]);
    let error = rpc_error(setup.set(None, Some("mirror")));
    assert_eq!(error.code, code::INVALID_PARAMS);
}

#[test]
fn signed_out_says_what_to_run() {
    let setup = start("signed-out", &[ORIGIN]);
    let (message, data) = setup.not_ready();
    assert_eq!(
        message,
        "gh isn't signed in to github.com. Run `gh auth login`."
    );
    assert_eq!(data.reason, NotReadyReason::SignedOut);
}

#[test]
fn a_host_that_doesnt_answer_gives_the_clis_output() {
    let setup = start("sign-in-offline", &[ORIGIN]);
    let (_, data) = setup.not_ready();
    assert_eq!(data.reason, NotReadyReason::CliFailed);
    assert!(data.output.unwrap().contains("connection refused"));
}

#[test]
fn a_missing_cli_says_which_one_to_install() {
    let setup = start("sign-in", &[("origin", "https://gitlab.com/acme/api.git")]);
    let (message, data) = setup.not_ready();
    assert!(message.starts_with("tako needs glab"), "{message}");
    assert_eq!(data.reason, NotReadyReason::CliMissing);
}

#[test]
fn an_unknown_host_waits_for_its_type() {
    let setup = start("sign-in", &[SELF_HOSTED]);
    let (_, data) = setup.not_ready();
    assert_eq!(data.reason, NotReadyReason::UnknownHost);
    assert_eq!(data.host.as_deref(), Some("git.example.com"));

    setup.set(Some(HostType::Gitlab), None).unwrap();
    assert_eq!(setup.not_ready().1.reason, NotReadyReason::CliMissing);

    setup.set(Some(HostType::Other), None).unwrap();
    assert_eq!(setup.not_ready().1.reason, NotReadyReason::OtherHost);
}

#[test]
fn a_repo_with_no_remote_has_no_host() {
    let setup = start("sign-in", &[]);
    let (message, data) = setup.not_ready();
    assert_eq!(message, "This folder has no git remote.");
    assert_eq!(data.reason, NotReadyReason::NoRemote);
}

#[test]
fn broken_repo_settings_are_reported() {
    let setup = start("sign-in", &[ORIGIN]);
    setup.set(None, Some("origin")).unwrap();
    let file = setup
        .takod
        .home()
        .join("repos/github.com/sam/api/settings.yaml");
    fs::write(file, "git: [\n").unwrap();
    assert_eq!(rpc_error(setup.check()).code, code::SETTINGS_BROKEN);
}

#[test]
fn a_missing_folder_is_refused() {
    let setup = start("sign-in", &[]);
    let missing = setup.client.check_git_host(setup.folder().join("missing"));
    assert_eq!(rpc_error(missing).code, code::BAD_FOLDER);
}
