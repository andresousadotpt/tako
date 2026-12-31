#![cfg(all(target_os = "macos", debug_assertions))]

mod check;
mod merged;
mod merged_with_no_pr;
mod order;
mod someone_elses;
mod watching;

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::git;
use tako_protocol::arm::{ArmStarted, ArmTurnEnded};
use tako_protocol::ask::{ErrorAskParams, ErrorSource, ShownError};
use tako_protocol::git_host::{GitHostSetParams, HostNotReadyData, HostType, NotReadyReason};
use tako_protocol::learner::LearnerReadParams;
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, DraftChange, DraftRepo, FailedStep, FailedStepReason, LfsServer,
    PullRequestEditParams, PullRequestEnd, PullRequestOpenParams, PullRequests, PushChange,
    PushPlace, RemoteOnNoHost, RemotePlace, RepoProgress, SendStep,
};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{CallError, Client, Notification, code, method};
use tako_testkit::fake_cli::FakeCli;
use tako_testkit::{TempHome, sample};
use takod::app_check::AppRule;

const SELDOM: Duration = Duration::from_secs(600);
const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const FAKE_CLI: &str = env!("CARGO_BIN_EXE_fake-cli");
const ONE_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - write: { path: client.rs, text: \"one\\n\" }\n    - end_turn\n";
const TITLE: &str = "Retry failed uploads";
const SUMMARY: &str = "Retry failed uploads\n\nOnly push() retries.";
const API_URL: &str = "https://github.com/acme/api/pull/12";
const WEB_URL: &str = "https://gitlab.com/acme/api/-/merge_requests/12";
const SECOND_ARM: (&str, &str) = ("writer-1", "writer-2");
const EVERY_CALL: [&str; 5] = ["sign-in", "find-none", "open", "read", "set-body"];

struct Repo {
    folder: tempfile::TempDir,
    remote: tempfile::TempDir,
    worktree: PathBuf,
    branch: String,
}

impl Repo {
    fn new(name: &str, url: &str) -> Repo {
        let remote = tempfile::tempdir().unwrap();
        git(remote.path(), &["init", "-q", "--bare"]);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        fs::create_dir(&path).unwrap();
        git(&path, &["init", "-q"]);
        for (name, value) in [
            ("user.name", "Example"),
            ("user.email", "example@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(&path, &["config", name, value]);
        }
        fs::write(path.join("README.md"), format!("# {name}\n")).unwrap();
        git(&path, &["add", "--all"]);
        git(&path, &["commit", "-q", "-m", "First"]);
        git(&path, &["remote", "add", "origin", url]);
        let remote_path = remote.path().to_string_lossy().into_owned();
        git(&path, &["push", "-q", &remote_path, "main"]);
        let ssh = ssh_to(remote.path());
        git(&path, &["config", "core.sshCommand", &ssh]);
        git(&path, &["config", "ssh.variant", "simple"]);
        git(&path, &["update-ref", "refs/remotes/origin/main", "main"]);
        let head = "refs/remotes/origin/HEAD";
        git(&path, &["symbolic-ref", head, "refs/remotes/origin/main"]);
        Repo {
            folder,
            remote,
            worktree: PathBuf::new(),
            branch: String::new(),
        }
    }

    fn path(&self) -> PathBuf {
        fs::read_dir(self.folder.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
    }

    fn remote_branches(&self) -> Vec<String> {
        let args = ["for-each-ref", "--format=%(refname:short)"];
        let printed = git(self.remote.path(), &args);
        printed.lines().map(str::to_string).collect()
    }

    fn is_pushed(&self) -> bool {
        self.remote_branches().contains(&self.branch)
    }

    fn pushed_commit(&self) -> String {
        git(self.remote.path(), &["rev-parse", &self.branch])
    }

    fn someone_else_pushes(&self) {
        let other = tempfile::tempdir().unwrap();
        let remote = self.remote.path().to_string_lossy().into_owned();
        git(other.path(), &["clone", "-q", "-b", "main", &remote, "."]);
        fs::write(other.path().join("theirs.txt"), "theirs\n").unwrap();
        git(other.path(), &["add", "--all"]);
        git(other.path(), &["commit", "-q", "-m", "Theirs"]);
        let refspec = format!("HEAD:refs/heads/{}", self.branch);
        git(other.path(), &["push", "-q", "origin", &refspec]);
    }
}

fn ssh_to(remote: &Path) -> String {
    let git = "for command; do :; done; set -- $command; exec /usr/bin/git ${1#git-}";
    format!("/bin/sh -c '{git} \"$0\"' {}", remote.display())
}

struct TestGit {
    programs: tempfile::TempDir,
}

impl TestGit {
    fn new() -> TestGit {
        let git = TestGit {
            programs: tempfile::tempdir().unwrap(),
        };
        let real = tako_testkit::git_with_no_settings();
        let folder = git.programs.path().display();
        let script = format!("PATH=\"{folder}:$PATH\" exec '{}' \"$@\"", real.display());
        git.add("git", &script);
        git
    }

    fn program(&self) -> PathBuf {
        self.programs.path().join("git")
    }

    fn hold_still(&self, arguments: &str) {
        let real = tako_testkit::git_with_no_settings();
        let folder = self.programs.path().display();
        let script = format!(
            "PATH=\"{folder}:$PATH\"\ncase \"$*\" in {arguments})\n: > '{folder}/asked'\nuntil [ -e '{folder}/go' ]; do /bin/sleep 0.05; done;;\nesac\nexec '{}' \"$@\"",
            real.display()
        );
        self.add("git", &script);
    }

    fn is_held(&self) -> bool {
        self.programs.path().join("asked").exists()
    }

    fn let_go(&self) {
        fs::write(self.programs.path().join("go"), "").unwrap();
    }

    fn add(&self, name: &str, script: &str) {
        let program = self.programs.path().join(name);
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
    }
}

struct Setup {
    git: TestGit,
    arms: Arms,
    viewer: Client,
    api: Repo,
    web: Repo,
    gh: FakeCli,
    glab: FakeCli,
}

impl Setup {
    fn new() -> Setup {
        Setup::that_polls_every(SELDOM)
    }

    fn that_polls_every(every: Duration) -> Setup {
        let writer = FakeAgent {
            name: "writer",
            script: ONE_TURN,
            extra: "",
        };
        Setup::with_agent(writer, every)
    }

    fn with_agent(agent: FakeAgent, every: Duration) -> Setup {
        let mut api = Repo::new("retry", "git@github.com:acme/api.git");
        let mut web = Repo::new("web", "git@gitlab.com:acme/api.git");
        let gh = FakeCli::new(Path::new(FAKE_CLI), "gh", &EVERY_CALL);
        let glab = FakeCli::with_changes(Path::new(FAKE_CLI), "glab", &EVERY_CALL, &[SECOND_ARM]);
        let test_git = TestGit::new();
        let home = Arc::new(TempHome::new());
        write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
        let takod = TestTakod::start_shared(home, |config| {
            config.app_rule = AppRule::ThisProcess;
            config.shipped_agents = Vec::new();
            config.git = test_git.program();
            config.gh = gh.program();
            config.glab = glab.program();
            config.poll_pull_requests_every = every;
        });
        let arms = Arms::open(takod, &[&api.path(), &web.path()]);
        let viewer = arms.takod.connect_as(ClientKind::Test);
        for repo in [&mut api, &mut web] {
            let id = viewer.identify_repo(repo.path()).unwrap().repo;
            let arm = arms.start_in(id, "writer", "Retry failed uploads");
            let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
            let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
            repo.worktree = started.folder;
            repo.branch = git(&repo.worktree, &["branch", "--show-current"]);
        }
        Setup {
            git: test_git,
            arms,
            viewer,
            api,
            web,
            gh,
            glab,
        }
    }

    fn with_a_summary() -> Setup {
        let setup = Setup::new();
        setup.write_summary();
        setup
    }

    fn write_summary(&self) {
        self.edit(DraftChange::Summary {
            text: SUMMARY.to_string(),
        });
    }

    fn session(&self) -> &SessionId {
        &self.arms.session
    }

    fn get(&self) -> PullRequests {
        self.viewer.pull_requests(self.session()).unwrap()
    }

    fn row(&self, repo: &Repo) -> DraftRepo {
        row_of(&self.get(), repo)
    }

    fn try_edit(&self, change: DraftChange) -> Result<PullRequests, CallError> {
        self.viewer.edit_pull_requests(&PullRequestEditParams {
            session: self.session().clone(),
            change,
        })
    }

    fn edit(&self, change: DraftChange) -> PullRequests {
        self.try_edit(change).unwrap()
    }

    fn write_a_commit_message(&self, repo: &Repo) {
        self.edit(DraftChange::CommitMessage {
            worktree: repo.worktree.clone(),
            text: COMMIT_MESSAGE.to_string(),
        });
    }

    fn leave_out(&self, repo: &Repo) -> PullRequests {
        self.edit(DraftChange::Include {
            worktree: repo.worktree.clone(),
            included: false,
        })
    }

    fn take_back(&self, repo: &Repo) -> PullRequests {
        self.edit(DraftChange::Include {
            worktree: repo.worktree.clone(),
            included: true,
        })
    }

    fn try_open(&self, passed_secrets: &[&str]) -> Result<PullRequests, CallError> {
        self.viewer.open_pull_requests(&PullRequestOpenParams {
            session: self.session().clone(),
            revision: self.get().draft.revision,
            passed_secrets: passed_secrets.iter().map(|id| id.to_string()).collect(),
        })
    }

    fn open(&self) -> PullRequests {
        assert!(self.try_open(&[]).unwrap().sending);
        self.when_done()
    }

    fn when_done(&self) -> PullRequests {
        self.states_until_done().pop().unwrap()
    }

    fn states_until_done(&self) -> Vec<PullRequests> {
        let mut states = Vec::new();
        while !states
            .last()
            .is_some_and(|state: &PullRequests| state.sending)
        {
            states = vec![self.next_state()];
        }
        while states.last().is_some_and(|state| state.sending) {
            states.push(self.next_state());
        }
        states
    }

    fn lfs_change_of(&self, repo: &Repo) -> PushChange {
        let failed = failure(&self.open(), repo);
        assert_eq!(
            (failed.step, failed.reason),
            (SendStep::Push, FailedStepReason::Changed)
        );
        let change = *failed.push_change.unwrap();
        assert_eq!(change.place, PushPlace::LfsServer);
        change
    }

    fn turn_hooks_on(&self, repo: &Repo, pre_commit: &str) {
        let id = self.row(repo).repo;
        let settings = self.arms.takod.home().join("repos").join(&id.0);
        fs::create_dir_all(&settings).unwrap();
        fs::write(settings.join("settings.yaml"), "git:\n  hooks: true\n").unwrap();
        let hook = repo.path().join(".git/hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, format!("#!/bin/sh\n{pre_commit}\n")).unwrap();
        fs::set_permissions(&hook, Permissions::from_mode(0o755)).unwrap();
    }

    fn next_state(&self) -> PullRequests {
        let is_state = |found: &Notification| found.method == method::PULL_REQUEST_CHANGED;
        params(&self.arms.next_where(is_state))
    }

    fn cant_open(&self) -> CantOpenData {
        let error = rpc_error(self.try_open(&[]));
        assert_eq!(error.code, code::CANT_OPEN, "{error:?}");
        error.data_as().unwrap()
    }
}

fn row_of(state: &PullRequests, repo: &Repo) -> DraftRepo {
    let is_it = |row: &&DraftRepo| row.worktree == repo.worktree;
    state.draft.repos.iter().find(is_it).unwrap().clone()
}

fn failure(state: &PullRequests, repo: &Repo) -> FailedStep {
    row_of(state, repo).failed.unwrap()
}

fn steps_shown(states: &[PullRequests], repo: &Repo) -> Vec<(Option<SendStep>, Option<SendStep>)> {
    let mut steps: Vec<_> = states
        .iter()
        .map(|state| progress(state, repo))
        .map(|progress| (progress.doing, progress.done))
        .collect();
    steps.dedup();
    steps
}

fn progress(state: &PullRequests, repo: &Repo) -> RepoProgress {
    let is_it = |progress: &&RepoProgress| progress.worktree == repo.worktree;
    state.progress.iter().find(is_it).unwrap().clone()
}

fn text_sent(cli: &FakeCli, command: &str) -> Vec<String> {
    cli.calls()
        .into_iter()
        .filter(|call| call.args.get(1).is_some_and(|name| name == command))
        .map(|call| call.stdin)
        .collect()
}

#[test]
fn the_draft_shows_what_a_push_would_do() {
    let setup = Setup::with_a_summary();
    let state = setup.get();
    assert_eq!(state.draft.summary, SUMMARY);
    assert!(!state.sending && state.pull_requests.is_empty());
    let api = row_of(&state, &setup.api);
    assert!(api.included && !api.is_pushed && !api.hooks_off);
    assert_eq!(api.title, TITLE);
    assert_eq!(api.branch, "tako/retry/writer-1");
    assert_eq!(api.push_to.as_deref(), Some("github.com/acme/api"));
    assert_eq!(api.host.as_deref(), Some("github.com"));
    assert_eq!(api.project.as_deref(), Some("acme/api"));
    assert_eq!(api.host_type, Some(HostType::Github));
    assert_eq!(api.base.as_deref(), Some("main"));
    assert_eq!(api.files_to_commit, ["client.rs"]);
    assert_eq!(api.own_commits, Some(0));
    let web = row_of(&state, &setup.web);
    assert_eq!(web.host.as_deref(), Some("gitlab.com"));
    assert_eq!(state.draft.repos[1], web);
    assert_eq!(setup.get(), state);
}

#[test]
fn an_edit_reaches_the_apps_and_survives() {
    let setup = Setup::with_a_summary();
    setup.edit(DraftChange::Title {
        worktree: setup.web.worktree.clone(),
        title: "Show a banner".to_string(),
    });
    setup.edit(DraftChange::Order {
        worktrees: vec![setup.web.worktree.clone(), setup.api.worktree.clone()],
    });
    let state = setup.leave_out(&setup.api);
    let seen = setup.arms.next_where(|notification| {
        notification.method == method::PULL_REQUEST_CHANGED
            && params::<PullRequests>(notification) == state
    });
    assert_eq!(params::<PullRequests>(&seen), setup.get());
    assert_eq!(state.draft.repos[0].title, "Show a banner");
    assert_eq!(state.draft.repos[1].title, TITLE);
    assert!(!state.draft.repos[1].included);
    let sessions = setup.arms.takod.home().join("sessions");
    let saved = sessions.join(&setup.session().0).join("pull-requests.yaml");
    assert!(fs::read_to_string(saved).unwrap().contains("Show a banner"));
    let unknown = setup.try_edit(DraftChange::Title {
        worktree: "/no/such/worktree".into(),
        title: "One".to_string(),
    });
    assert_eq!(rpc_error(unknown).code, code::NOT_FOUND);
}

#[test]
fn two_repos_open_two_linked_pull_requests() {
    let setup = Setup::with_a_summary();
    let done = setup.open();
    let urls: Vec<&str> = done
        .pull_requests
        .iter()
        .map(|opened| opened.url.as_str())
        .collect();
    assert_eq!(urls, [API_URL, WEB_URL]);
    for (repo, cli) in [(&setup.api, &setup.gh), (&setup.web, &setup.glab)] {
        let row = row_of(&done, repo);
        assert!(row.is_pushed && row.failed.is_none(), "{row:?}");
        let head = git(&repo.worktree, &["rev-parse", "HEAD"]);
        assert_eq!(repo.pushed_commit(), head);
        assert_eq!(git(&repo.worktree, &["log", "-1", "--format=%s"]), TITLE);
        assert_eq!(git(&repo.worktree, &["status", "--porcelain"]), "");
        let first_text = &text_sent(cli, "create")[0];
        assert!(first_text.starts_with(SUMMARY), "{first_text}");
        assert!(first_text.contains("**In this repo**\n\n- `client.rs`"));
    }
    let api_links = &text_sent(&setup.gh, "edit")[0];
    assert!(api_links.starts_with("Tries three times.\n\n<!-- tako:links -->"));
    assert!(api_links.contains(&format!("1. {API_URL} (this one)\n2. {WEB_URL}\n")));
    let web_links = &text_sent(&setup.glab, "update")[0];
    assert!(web_links.contains(&format!("1. {API_URL}\n2. {WEB_URL} (this one)\n")));
}

#[test]
fn one_repo_left_out_isnt_committed_or_pushed_and_one_pull_request_has_no_links() {
    let setup = Setup::with_a_summary();
    setup.leave_out(&setup.web);
    let done = setup.open();
    assert_eq!(done.pull_requests.len(), 1);
    assert!(!setup.web.is_pushed());
    assert_eq!(setup.row(&setup.web).files_to_commit, ["client.rs"]);
    assert!(text_sent(&setup.gh, "edit").is_empty());
    assert!(setup.glab.calls().is_empty());
}

#[test]
fn a_rejected_push_opens_no_pull_request() {
    let setup = Setup::with_a_summary();
    setup.web.someone_else_pushes();
    let theirs = setup.web.pushed_commit();
    let done = setup.open();
    let failed = failure(&done, &setup.web);
    assert_eq!(failed.step, SendStep::Push);
    assert_eq!(failed.reason, FailedStepReason::Rejected);
    let command = format!("git push origin {}", setup.web.branch);
    assert_eq!(failed.command.as_deref(), Some(command.as_str()));
    assert!(failed.output.starts_with("! [rejected]"), "{failed:?}");
    assert!(row_of(&done, &setup.api).is_pushed);
    assert!(!row_of(&done, &setup.web).is_pushed);
    assert_eq!(progress(&done, &setup.api).done, Some(SendStep::Push));
    let stopped = progress(&done, &setup.web);
    assert_eq!(
        (stopped.doing, stopped.done),
        (None, Some(SendStep::Commit))
    );
    assert_eq!(setup.web.pushed_commit(), theirs);
    assert!(done.pull_requests.is_empty());
    assert!(text_sent(&setup.gh, "create").is_empty());
    let asked = setup.viewer.ask_about_error(&ErrorAskParams {
        source: ErrorSource::Push {
            session: setup.session().clone(),
            worktree: setup.web.worktree.clone(),
        },
        shown: ShownError {
            message: "Someone else pushed.".to_string(),
            output: failed.output,
            at: "2026-12-23T09:00:00Z".to_string(),
        },
        folder: None,
    });
    let session = asked.unwrap().session;
    let file = setup
        .arms
        .takod
        .home()
        .join(format!("sessions/{session}.yaml"));
    let text = fs::read_to_string(file).unwrap();
    assert!(text.contains(&command), "{text}");
}

#[test]
fn takod_says_if_a_worktree_is_still_as_tako_left_it() {
    let setup = Setup::with_a_summary();
    setup.web.someone_else_pushes();
    let is_as_tako_left_it = || setup.row(&setup.web).is_as_tako_left_it;
    assert!(!is_as_tako_left_it());
    let done = setup.open();
    assert!(row_of(&done, &setup.web).is_as_tako_left_it);
    let later = setup.web.worktree.join("later.rs");
    fs::write(&later, "later\n").unwrap();
    assert!(!is_as_tako_left_it());
    fs::remove_file(&later).unwrap();
    assert!(is_as_tako_left_it());
    let commit = ["commit", "-q", "--allow-empty", "-m", "Not tako's"];
    git(&setup.web.worktree, &commit);
    assert!(!is_as_tako_left_it());
}

#[test]
fn a_second_pull_request_that_fails_goes_on_from_there() {
    let setup = Setup::with_a_summary();
    setup.glab.remove("open");
    setup.glab.add("glab", "open-failed", &[SECOND_ARM]);
    let stopped = setup.open();
    let failed = failure(&stopped, &setup.web);
    assert_eq!(
        (failed.step, failed.reason),
        (SendStep::Open, FailedStepReason::Command)
    );
    assert!(failed.output.contains("502"), "{failed:?}");
    assert_eq!(stopped.pull_requests.len(), 1);
    assert!(setup.api.is_pushed() && setup.web.is_pushed());
    let pushed = setup.web.pushed_commit();

    setup.glab.remove("open-failed");
    setup.glab.add("glab", "open", &[SECOND_ARM]);
    setup.gh.remove("find-none");
    setup.gh.add("gh", "find", &[]);
    let done = setup.open();
    assert_eq!(done.pull_requests.len(), 2);
    assert!(row_of(&done, &setup.web).failed.is_none());
    assert_eq!(setup.web.pushed_commit(), pushed);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
    assert_eq!(text_sent(&setup.gh, "edit").len(), 1);
}

#[test]
fn a_possible_secret_stops_everything_until_you_pass_it() {
    let setup = Setup::with_a_summary();
    let token = sample::github_token();
    let text = format!("one\nconst token = '{token}'\n");
    fs::write(setup.web.worktree.join("client.test.ts"), text).unwrap();
    let refused = setup.cant_open();
    assert_eq!(refused.reason, CantOpenReason::Secret);
    assert_eq!((refused.secrets.len(), refused.more_secrets), (1, 0));
    let secret = &refused.secrets[0];
    assert_eq!((secret.path.as_str(), secret.line), ("client.test.ts", 2));
    assert_eq!(secret.text, "const token = '[REDACTED]'");
    assert_eq!(setup.row(&setup.api).files_to_commit, ["client.rs"]);
    assert!(!setup.api.is_pushed() && !setup.web.is_pushed());
    setup.try_open(&[&secret.id]).unwrap();
    assert_eq!(setup.when_done().pull_requests.len(), 2);
    assert!(setup.web.is_pushed());
}

#[test]
fn a_secret_in_the_new_commit_stops_the_push_and_says_where_it_is() {
    let setup = Setup::with_a_summary();
    let token = sample::github_token();
    let adds_it = format!("echo \"const token = '{token}'\" > made.ts\ngit add made.ts");
    setup.turn_hooks_on(&setup.web, &adds_it);
    let done = setup.open();
    let failed = failure(&done, &setup.web);
    assert_eq!(
        (failed.step, failed.reason),
        (SendStep::Commit, FailedStepReason::Secret)
    );
    assert_eq!((failed.secrets.len(), failed.more_secrets), (1, 0));
    let secret = &failed.secrets[0];
    assert_eq!((secret.path.as_str(), secret.line), ("made.ts", 1));
    assert_eq!(secret.text, "const token = '[REDACTED]'");
    let head = git(&setup.web.worktree, &["rev-parse", "HEAD"]);
    assert_eq!(secret.commit.as_ref(), Some(&head));
    assert!(!setup.api.is_pushed() && !setup.web.is_pushed());
    setup.try_open(&[&secret.id]).unwrap();
    assert_eq!(setup.when_done().pull_requests.len(), 2);
    assert_eq!(setup.web.pushed_commit(), head);
}

#[test]
fn each_repo_shows_the_step_its_in_and_the_last_one_it_finished() {
    use SendStep::{Commit, Link, Open, Push};
    let setup = Setup::with_a_summary();
    assert!(setup.get().progress.is_empty());
    let revision = setup.get().draft.revision;
    let answer = setup.try_open(&[]).unwrap();
    assert_eq!(answer.draft.revision, revision);
    let states = setup.states_until_done();
    let every_step = [
        (None, None),
        (Some(Commit), None),
        (None, Some(Commit)),
        (Some(Push), Some(Commit)),
        (None, Some(Push)),
        (Some(Open), Some(Push)),
        (None, Some(Open)),
        (Some(Link), Some(Open)),
        (None, Some(Link)),
    ];
    for repo in [&setup.api, &setup.web] {
        assert_eq!(steps_shown(&states, repo), every_step);
    }
    let both_work = |state: &PullRequests| state.progress.iter().all(|repo| repo.doing.is_some());
    assert!(!states.iter().any(both_work));
    assert_eq!(setup.get().progress, states.last().unwrap().progress);
}

#[test]
fn a_signed_out_cli_stops_it_before_any_commit() {
    let setup = Setup::with_a_summary();
    setup.glab.remove("sign-in");
    setup.glab.add("glab", "signed-out", &[]);
    let error = rpc_error(setup.try_open(&[]));
    assert_eq!(error.code, code::HOST_NOT_READY);
    let data: HostNotReadyData = error.data_as().unwrap();
    assert_eq!(data.reason, NotReadyReason::SignedOut);
    assert_eq!(data.repo, Some(setup.row(&setup.web).repo));
    assert_eq!(setup.row(&setup.api).files_to_commit, ["client.rs"]);
}

#[test]
fn a_missing_cli_stops_it_before_any_commit() {
    let setup = Setup::with_a_summary();
    fs::remove_file(setup.gh.program()).unwrap();
    let error = rpc_error(setup.try_open(&[]));
    assert_eq!(error.code, code::HOST_NOT_READY);
    let data: HostNotReadyData = error.data_as().unwrap();
    assert_eq!(data.reason, NotReadyReason::CliMissing);
    assert_eq!(setup.row(&setup.api).files_to_commit, ["client.rs"]);
    assert!(!setup.api.is_pushed());
}

#[test]
fn an_unfinished_draft_or_an_old_revision_opens_nothing() {
    let setup = Setup::new();
    assert_eq!(setup.cant_open().reason, CantOpenReason::NoSummary);
    setup.write_summary();
    let seen = setup.get().draft.revision;
    fs::write(setup.api.worktree.join("later.rs"), "later\n").unwrap();
    let old = setup.viewer.open_pull_requests(&PullRequestOpenParams {
        session: setup.session().clone(),
        revision: seen,
        passed_secrets: Vec::new(),
    });
    let error = rpc_error(old);
    let data: CantOpenData = error.data_as().unwrap();
    assert_eq!(data.reason, CantOpenReason::Revision);
    git(&setup.api.worktree, &["switch", "-q", "-c", "elsewhere"]);
    let elsewhere = setup.cant_open();
    assert_eq!(elsewhere.reason, CantOpenReason::OtherBranch);
    assert_eq!(elsewhere.repo, Some(setup.row(&setup.api).repo));
    assert!(setup.row(&setup.api).on_other_branch);
    assert!(!setup.row(&setup.web).on_other_branch);
    setup.leave_out(&setup.api);
    setup.leave_out(&setup.web);
    assert_eq!(setup.cant_open().reason, CantOpenReason::NoRepo);
    assert!(setup.gh.calls().is_empty() && setup.glab.calls().is_empty());
}

#[test]
fn a_remote_with_two_push_urls_opens_nothing() {
    let setup = Setup::with_a_summary();
    let other = tempfile::tempdir().unwrap();
    git(other.path(), &["init", "-q", "--bare"]);
    let other_url = other.path().to_string_lossy().into_owned();
    for url in ["git@github.com:acme/api.git", &other_url] {
        let add = ["remote", "set-url", "--add", "--push", "origin", url];
        git(&setup.api.path(), &add);
    }
    let row = setup.row(&setup.api);
    assert_eq!((row.push_to, row.several_push_urls), (None, true));
    let refused = setup.cant_open();
    assert_eq!(refused.reason, CantOpenReason::SeveralPushUrls);
    assert_eq!(refused.repo, Some(row.repo));
    assert!(!setup.api.is_pushed() && !setup.web.is_pushed());
    assert_eq!(git(other.path(), &["for-each-ref"]), "");
    assert_eq!(setup.row(&setup.api).files_to_commit, ["client.rs"]);
}

#[test]
fn a_push_url_that_changes_after_you_looked_gets_no_push() {
    let setup = Setup::with_a_summary();
    let new_url = "git remote set-url --push origin git@github.com:sam/api.git";
    setup.turn_hooks_on(&setup.api, new_url);
    let done = setup.open();
    let failed = failure(&done, &setup.api);
    assert_eq!(
        (failed.step, failed.reason),
        (SendStep::Push, FailedStepReason::Changed)
    );
    let change = PushChange {
        place: PushPlace::PushUrl,
        you_saw: Some("github.com/acme/api".to_string()),
        now: vec!["github.com/sam/api".to_string()],
    };
    assert_eq!(failed.push_change.as_deref(), Some(&change));
    assert!(!setup.api.is_pushed() && !setup.web.is_pushed());
    assert!(done.pull_requests.is_empty());
}

fn use_lfs(setup: &Setup, repo: &Repo, server: &str) -> PathBuf {
    let log = repo.remote.path().join("lfs-calls");
    let script = format!("echo \"$*\" >> '{}'", log.display());
    setup.git.add("git-lfs", &script);
    for (name, value) in [("filter.lfs.clean", "cat"), ("lfs.url", server)] {
        git(&repo.path(), &["config", name, value]);
    }
    fs::write(repo.worktree.join(".gitattributes"), "*.rs filter=lfs\n").unwrap();
    log
}

#[test]
fn a_repos_own_lfs_server_shows_before_it_gets_the_files() {
    let setup = Setup::with_a_summary();
    assert_eq!(setup.row(&setup.api).lfs_server, LfsServer::None);
    let log = use_lfs(&setup, &setup.api, "https://sam@lfs.example.com/acme/api");
    let other = LfsServer::Other {
        place: "lfs.example.com/acme/api".to_string(),
    };
    assert_eq!(setup.row(&setup.api).lfs_server, other);
    assert_eq!(setup.row(&setup.web).lfs_server, LfsServer::None);
    setup.open();
    let sent = format!("push origin refs/heads/{}\n", setup.api.branch);
    assert_eq!(fs::read_to_string(&log).unwrap(), sent);
    assert!(setup.api.is_pushed());
}

#[test]
fn an_lfs_server_that_changes_after_you_looked_gets_no_file() {
    let setup = Setup::with_a_summary();
    let log = use_lfs(&setup, &setup.api, "https://lfs.example.com/acme/api");
    let new_server = "git config lfs.url https://sam:not-a-password@files.example.com/acme/api";
    setup.turn_hooks_on(&setup.api, new_server);
    let change = setup.lfs_change_of(&setup.api);
    assert_eq!(change.you_saw.as_deref(), Some("lfs.example.com/acme/api"));
    assert_eq!(change.now, ["files.example.com/acme/api"]);
    assert!(!setup.api.is_pushed() && !setup.web.is_pushed() && !log.exists());
}

#[test]
fn an_lfs_server_tako_cant_tell_doesnt_stop_the_push() {
    let setup = Setup::with_a_summary();
    let log = use_lfs(&setup, &setup.api, "somewhere");
    assert_eq!(setup.row(&setup.api).lfs_server, LfsServer::Unknown);
    let done = setup.open();
    assert_eq!(row_of(&done, &setup.api).failed, None);
    assert!(setup.api.is_pushed() && log.exists());
}

#[test]
fn an_lfs_server_tako_can_tell_only_now_gets_no_file() {
    let setup = Setup::with_a_summary();
    let log = use_lfs(&setup, &setup.api, "somewhere");
    let new_server = "git config lfs.url https://lfs.example.com/acme/api";
    setup.turn_hooks_on(&setup.api, new_server);
    let change = setup.lfs_change_of(&setup.api);
    assert_eq!(change.you_saw, None);
    assert_eq!(change.now, ["lfs.example.com/acme/api"]);
    assert!(!setup.api.is_pushed() && !log.exists());
}

#[test]
fn a_remote_on_no_git_host_opens_nothing() {
    let setup = Setup::with_a_summary();
    let set = ["remote", "set-url", "--push", "origin", "/srv/git/api.git"];
    git(&setup.api.path(), &set);
    let row = setup.row(&setup.api);
    assert_eq!((row.push_to, row.several_push_urls), (None, false));
    let backup = RemoteOnNoHost {
        name: "origin".to_string(),
        goes_to: RemotePlace::Folder {
            path: "/srv/git/api.git".into(),
        },
    };
    assert_eq!(row.remote_on_no_host, Some(backup.clone()));
    let error = rpc_error(setup.try_open(&[]));
    let data: HostNotReadyData = error.data_as().unwrap();
    assert_eq!(data.reason, NotReadyReason::NoRemote);
    git(
        &setup.api.path(),
        &["remote", "set-url", "origin", "/srv/git/api.git"],
    );
    let row = setup.row(&setup.api);
    assert_eq!((row.host, row.remote_on_no_host), (None, Some(backup)));
}

#[test]
fn a_host_you_call_something_else_leaves_its_repo_out() {
    let setup = Setup::with_a_summary();
    let new_url = [
        "remote",
        "set-url",
        "origin",
        "git@git.example.com:acme/api.git",
    ];
    git(&setup.api.path(), &new_url);
    let row = setup.row(&setup.api);
    assert_eq!(row.host.as_deref(), Some("git.example.com"));
    assert!(row.has_remote && row.included && row.host_type.is_none());
    let error = rpc_error(setup.try_open(&[]));
    let data: HostNotReadyData = error.data_as().unwrap();
    assert_eq!(data.reason, NotReadyReason::UnknownHost);
    let runs = |host_type: HostType| {
        let params = GitHostSetParams {
            folder: setup.api.worktree.clone(),
            host_type: Some(host_type),
            base_remote: None,
        };
        setup.viewer.set_git_host(&params).unwrap();
        let row = setup.row(&setup.api);
        assert_eq!(row.host_type, Some(host_type));
        row.included
    };
    assert!(runs(HostType::Gitlab));
    assert!(!runs(HostType::Other));
    assert_eq!(setup.open().pull_requests.len(), 1);
    assert!(setup.web.is_pushed() && !setup.api.is_pushed());
    assert_eq!(setup.row(&setup.api).files_to_commit, ["client.rs"]);
}

#[test]
fn a_repo_with_no_remote_opens_nothing_until_you_leave_it_out() {
    let setup = Setup::with_a_summary();
    git(&setup.api.path(), &["remote", "remove", "origin"]);
    let row = setup.row(&setup.api);
    assert!(!row.has_remote && row.host.is_none());
    let error = rpc_error(setup.try_open(&[]));
    let data: HostNotReadyData = error.data_as().unwrap();
    assert_eq!(data.reason, NotReadyReason::NoRemote);
    assert_eq!((data.repo, data.remotes), (Some(row.repo), Vec::new()));
    assert!(!setup.web.is_pushed());
    setup.leave_out(&setup.api);
    assert_eq!(setup.open().pull_requests.len(), 1);
    assert!(setup.web.is_pushed() && !setup.api.is_pushed());
}

const COMMIT_MESSAGE: &str = "Answer a retry once";

fn both_are_open() -> Setup {
    open_both(Setup::with_a_summary())
}

fn open_both(setup: Setup) -> Setup {
    setup.open();
    for (cli, name) in [(&setup.gh, "gh"), (&setup.glab, "glab")] {
        cli.remove("find-none");
        cli.add(name, "find", &[]);
    }
    setup
}

fn message_of_the_last_commit(repo: &Repo) -> String {
    git(&repo.worktree, &["log", "-1", "--format=%s"])
}

#[test]
fn new_work_goes_to_the_same_pull_request() {
    let setup = both_are_open();
    let first = setup.api.pushed_commit();
    let title = setup.get().pull_requests[0].title.clone();
    fs::write(setup.api.worktree.join("later.rs"), "later\n").unwrap();
    let row = setup.row(&setup.api);
    assert!(!row.is_pushed && row.has_new_work());
    let refused = setup.cant_open();
    assert_eq!(refused.reason, CantOpenReason::NoCommitMessage);
    assert_eq!(refused.repo, Some(row.repo));
    assert_eq!(message_of_the_last_commit(&setup.api), TITLE);
    setup.write_a_commit_message(&setup.api);
    let done = setup.open();
    assert_ne!(setup.api.pushed_commit(), first);
    assert_eq!(message_of_the_last_commit(&setup.api), COMMIT_MESSAGE);
    let opened = &done.pull_requests[0];
    assert_eq!(opened.commit, setup.api.pushed_commit());
    assert_eq!(opened.title, title);
    let row = row_of(&done, &setup.api);
    assert_eq!(row.commit_message, "");
    assert!(!row.has_new_work());
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
}

fn black_boxes(setup: &Setup) -> Vec<(String, u32)> {
    let boxes = setup.viewer.learner_debt().unwrap().black_boxes;
    let mut rows: Vec<_> = boxes.into_iter().map(|own| (own.path, own.times)).collect();
    rows.sort();
    rows
}

#[test]
fn code_you_ship_and_never_read_is_a_black_box() {
    let setup = both_are_open();
    let row = |path: &str| (path.to_string(), 1);
    assert_eq!(black_boxes(&setup), [row("client.rs"), row("client.rs")]);
    fs::write(setup.api.worktree.join("later.rs"), "later\n").unwrap();
    setup.write_a_commit_message(&setup.api);
    setup.open();
    let seen = [row("client.rs"), row("client.rs"), row("later.rs")];
    assert_eq!(black_boxes(&setup), seen);
    let read = LearnerReadParams {
        session: setup.session().clone(),
        repo: setup.row(&setup.api).repo,
        path: "client.rs".to_string(),
    };
    setup.viewer.learner_read(&read).unwrap();
    assert_eq!(black_boxes(&setup), seen[1..]);
}

#[test]
fn only_the_repos_with_new_work_get_a_push_and_the_texts_stay() {
    let setup = both_are_open();
    let web = setup.web.pushed_commit();
    let calls_for_web = setup.glab.calls().len();
    let new_summary = "Another summary".to_string();
    setup.edit(DraftChange::Summary { text: new_summary });
    fs::write(setup.api.worktree.join("later.rs"), "later\n").unwrap();
    git(&setup.api.worktree, &["add", "--all"]);
    git(&setup.api.worktree, &["commit", "-q", "-m", "By an arm"]);
    let row = setup.row(&setup.api);
    assert_eq!((row.new_commits, row.files_to_commit.len()), (1, 0));
    let done = setup.open();
    let [run] = done.progress.as_slice() else {
        panic!("{:?} ran", done.progress);
    };
    assert_eq!(run.worktree, setup.api.worktree);
    assert!(run.had_a_pull_request);
    assert_eq!(message_of_the_last_commit(&setup.api), "By an arm");
    assert_eq!(done.pull_requests[0].commit, setup.api.pushed_commit());
    assert_eq!(setup.web.pushed_commit(), web);
    assert_eq!(setup.glab.calls().len(), calls_for_web);
    assert_eq!(text_sent(&setup.gh, "edit").len(), 1);
}

#[test]
fn a_change_you_take_back_is_new_work_too() {
    let setup = both_are_open();
    fs::remove_file(setup.api.worktree.join("client.rs")).unwrap();
    let row = setup.row(&setup.api);
    assert_eq!(row.files_to_commit, ["client.rs"]);
    setup.write_a_commit_message(&setup.api);
    setup.open();
    let files = git(
        setup.api.remote.path(),
        &["ls-tree", "--name-only", &setup.api.branch],
    );
    assert_eq!(files, "README.md");
}

#[test]
fn a_host_that_doesnt_answer_after_the_push_keeps_the_pull_request() {
    let setup = both_are_open();
    fs::write(setup.api.worktree.join("later.rs"), "later\n").unwrap();
    setup.write_a_commit_message(&setup.api);
    setup.gh.remove("find");
    let done = setup.open();
    assert!(row_of(&done, &setup.api).failed.is_none());
    assert_eq!(done.pull_requests.len(), 2);
    assert_eq!(done.pull_requests[0].commit, setup.api.pushed_commit());
}

#[test]
fn a_push_of_new_work_that_fails_goes_on_with_the_same_repos() {
    let setup = both_are_open();
    for repo in [&setup.api, &setup.web] {
        fs::write(repo.worktree.join("later.rs"), "later\n").unwrap();
        setup.write_a_commit_message(repo);
    }
    let remote = setup.web.remote.path().to_path_buf();
    let away = remote.with_extension("away");
    fs::rename(&remote, &away).unwrap();
    let stopped = setup.open();
    let failed = failure(&stopped, &setup.web);
    assert_eq!(
        (failed.step, failed.reason),
        (SendStep::Push, FailedStepReason::Command)
    );
    fs::rename(&away, &remote).unwrap();
    let done = setup.open();
    assert_eq!(done.progress.len(), 2);
    for (repo, opened) in [&setup.api, &setup.web]
        .into_iter()
        .zip(&done.pull_requests)
    {
        assert_eq!(opened.commit, repo.pushed_commit());
        assert_eq!(message_of_the_last_commit(repo), COMMIT_MESSAGE);
    }
}

#[test]
fn an_unknown_session_isnt_found() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let unknown = client.pull_requests(&SessionId("none".to_string()));
    assert_eq!(rpc_error(unknown).code, code::NOT_FOUND);
}

const MERGED: Option<PullRequestEnd> = Some(PullRequestEnd::Merged);
const CLOSED: Option<PullRequestEnd> = Some(PullRequestEnd::Closed);
const FIXTURE_COMMIT: &str = "9f2c4e1b7a3d5c6e8f0a1b2c3d4e5f6a7b8c9d0e";
const NEW_API_URL: &str = "https://github.com/acme/api/pull/15";

fn api_merges(setup: &Setup) {
    api_ends(setup, "read-merged");
}

fn api_closes(setup: &Setup) {
    api_ends(setup, "read-closed");
}

fn api_ends(setup: &Setup, answer: &str) {
    let last = [(FIXTURE_COMMIT, setup.api.pushed_commit())];
    let last = last.each_ref().map(|(from, to)| (*from, to.as_str()));
    setup.gh.remove("find");
    setup.gh.add("gh", "find-none", &[]);
    setup.gh.remove("read");
    setup.gh.add("gh", answer, &last);
    let of_the_new_one = [
        ("pulls/12", "pulls/15"),
        ("pull/12", "pull/15"),
        ("\"12\"", "\"15\""),
        (": 12,", ": 15,"),
        (TITLE, COMMIT_MESSAGE),
    ];
    for name in ["open", "read", "set-body"] {
        setup.gh.add("gh", name, &of_the_new_one);
    }
}

fn write_new_work(setup: &Setup, repo: &Repo) {
    fs::write(repo.worktree.join("later.rs"), "later\n").unwrap();
    setup.write_a_commit_message(repo);
}

fn check_ended(setup: &Setup) -> PullRequests {
    setup.viewer.check_ended(setup.session()).unwrap()
}

#[test]
fn new_work_after_a_merge_opens_a_new_pull_request() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    api_merges(&setup);
    let before = setup.get();
    assert_eq!(row_of(&before, &setup.api).ended, None);
    let web = setup.web.pushed_commit();
    let checked = check_ended(&setup);
    assert_eq!(row_of(&checked, &setup.api).ended, MERGED);
    assert_eq!(row_of(&checked, &setup.web).ended, None);
    assert!(checked.draft.revision > before.draft.revision);
    assert_eq!(setup.get(), checked);

    let done = setup.open();
    let urls: Vec<&str> = done.pull_requests.iter().map(|o| o.url.as_str()).collect();
    assert_eq!(urls, [NEW_API_URL, WEB_URL]);
    assert_eq!(done.pull_requests[0].title, COMMIT_MESSAGE);
    assert_eq!(done.pull_requests[0].commit, setup.api.pushed_commit());
    assert_eq!(message_of_the_last_commit(&setup.api), COMMIT_MESSAGE);
    let row = row_of(&done, &setup.api);
    assert!(row.ended.is_none() && !row.has_new_work() && row.failed.is_none());
    assert_eq!(done.progress.len(), 1);
    assert!(progress(&done, &setup.api).had_ended);
    assert!(text_sent(&setup.gh, "create")[1].starts_with(SUMMARY));
    assert_eq!(setup.web.pushed_commit(), web);
    let new_links = format!("1. {NEW_API_URL} (this one)\n2. {WEB_URL}\n");
    assert!(text_sent(&setup.gh, "edit")[1].contains(&new_links));
    let new_links = format!("1. {NEW_API_URL}\n2. {WEB_URL} (this one)\n");
    assert!(text_sent(&setup.glab, "update")[1].contains(&new_links));
}

#[test]
fn a_repo_you_leave_out_keeps_its_links() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    setup.leave_out(&setup.web);
    api_merges(&setup);
    check_ended(&setup);
    assert_eq!(setup.open().pull_requests[0].url, NEW_API_URL);
    assert_eq!(text_sent(&setup.glab, "update").len(), 1);
}

fn only_api_is_open() -> Setup {
    let setup = Setup::with_a_summary();
    setup.leave_out(&setup.web);
    setup.open();
    setup.gh.remove("find-none");
    setup.gh.add("gh", "find", &[]);
    setup
}

fn worktrees_in_the_run(state: &PullRequests) -> Vec<&Path> {
    let progress = state.progress.iter();
    progress.map(|repo| repo.worktree.as_path()).collect()
}

#[test]
fn a_repo_you_take_back_later_runs_alone_and_the_open_one_gets_its_link() {
    let setup = only_api_is_open();
    let api = setup.api.pushed_commit();
    assert!(!setup.row(&setup.web).added_later);
    let row = row_of(&setup.take_back(&setup.web), &setup.web);
    assert!(row.included && row.added_later);
    assert!(!setup.web.is_pushed());
    assert!(setup.glab.calls().is_empty());
    assert_eq!(setup.get().pull_requests.len(), 1);

    let done = setup.open();
    assert_eq!(worktrees_in_the_run(&done), [setup.web.worktree.as_path()]);
    assert!(progress(&done, &setup.web).added_later);
    let urls: Vec<&str> = done.pull_requests.iter().map(|o| o.url.as_str()).collect();
    assert_eq!(urls, [API_URL, WEB_URL]);
    let row = row_of(&done, &setup.web);
    assert!(row.is_pushed && !row.added_later);
    assert_eq!(setup.api.pushed_commit(), api);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
    let links = format!("1. {API_URL} (this one)\n2. {WEB_URL}\n");
    assert!(text_sent(&setup.gh, "edit")[0].contains(&links));
    let links = format!("1. {API_URL}\n2. {WEB_URL} (this one)\n");
    assert!(text_sent(&setup.glab, "update")[0].contains(&links));
}

#[test]
fn a_repo_you_left_out_stays_out_of_a_push_of_new_work() {
    let setup = only_api_is_open();
    write_new_work(&setup, &setup.api);
    let done = setup.open();
    assert_eq!(worktrees_in_the_run(&done), [setup.api.worktree.as_path()]);
    assert_eq!(done.pull_requests.len(), 1);
    assert!(!setup.web.is_pushed() && setup.glab.calls().is_empty());
}

#[test]
fn a_repo_you_take_back_goes_with_the_new_work() {
    let setup = only_api_is_open();
    write_new_work(&setup, &setup.api);
    setup.take_back(&setup.web);
    let done = setup.open();
    let both = [&setup.api, &setup.web].map(|repo| repo.worktree.as_path());
    assert_eq!(worktrees_in_the_run(&done), both);
    assert_eq!(done.pull_requests.len(), 2);
    assert_eq!(message_of_the_last_commit(&setup.api), COMMIT_MESSAGE);
    assert_eq!(message_of_the_last_commit(&setup.web), TITLE);
}

#[test]
fn a_repo_you_take_back_and_leave_out_again_opens_nothing() {
    let setup = only_api_is_open();
    setup.take_back(&setup.web);
    let row = row_of(&setup.leave_out(&setup.web), &setup.web);
    assert!(!row.included && !row.added_later);
    assert_eq!(setup.cant_open().reason, CantOpenReason::NoRepo);
    assert!(!setup.web.is_pushed() && setup.glab.calls().is_empty());
}

#[test]
fn a_merged_pull_request_keeps_its_links() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    api_merges(&setup);
    check_ended(&setup);
    setup.glab.remove("read");
    setup.glab.add("glab", "read-merged", &[]);
    assert_eq!(setup.open().pull_requests[0].url, NEW_API_URL);
    assert_eq!(text_sent(&setup.glab, "update").len(), 1);
}

#[test]
fn a_merge_after_you_looked_asks_again_before_any_commit() {
    ends_after_you_looked(api_merges, MERGED);
}

#[test]
fn a_close_after_you_looked_asks_again_before_any_commit() {
    ends_after_you_looked(api_closes, CLOSED);
}

fn ends_after_you_looked(api_ends: fn(&Setup), ended: Option<PullRequestEnd>) {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    let pushed = setup.api.pushed_commit();
    api_ends(&setup);
    assert_eq!(setup.cant_open().reason, CantOpenReason::Revision);
    let row = setup.row(&setup.api);
    assert_eq!(row.ended, ended);
    assert_eq!(row.files_to_commit, ["later.rs"]);
    assert_eq!(setup.api.pushed_commit(), pushed);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
    assert_eq!(setup.open().pull_requests[0].url, NEW_API_URL);
}

#[test]
fn a_merge_during_the_push_opens_nothing_until_you_look_again() {
    let setup = both_are_open();
    let row = ends_during_the_push(&setup, "read-merged", FailedStepReason::Merged);
    assert_eq!(row.ended, MERGED);
    a_new_one_opens_once_you_look_again(&setup, "read-merged");
}

#[test]
fn a_close_during_the_push_opens_nothing_until_you_look_again() {
    let setup = both_are_open();
    let row = ends_during_the_push(&setup, "read-closed", FailedStepReason::Closed);
    assert_eq!(row.ended, CLOSED);
    api_closes(&setup);
    let row = row_of(&check_ended(&setup), &setup.api);
    assert_eq!((row.ended, row.new_commits), (CLOSED, 1));
    setup.gh.remove("read-closed");
    a_new_one_opens_once_you_look_again(&setup, "read-closed");
}

fn ends_during_the_push(setup: &Setup, answer: &str, reason: FailedStepReason) -> DraftRepo {
    write_new_work(setup, &setup.api);
    let before = setup.api.pushed_commit();
    let later = [(FIXTURE_COMMIT, before.as_str())];
    let later = FakeCli::with_changes(Path::new(FAKE_CLI), "gh", &[answer, "find-none"], &later);
    let (from, to) = (later.program(), setup.gh.program());
    let (from, to) = (from.parent().unwrap(), to.parent().unwrap());
    let swap = |new: &str, old: &str| {
        format!(
            "/bin/cp {}/{new}.yaml {}/{old}.yaml",
            from.display(),
            to.display()
        )
    };
    let ends = [swap(answer, "read"), swap("find-none", "find")];
    setup.turn_hooks_on(&setup.api, &ends.join("\n"));
    let stopped = setup.open();
    let failed = failure(&stopped, &setup.api);
    assert_eq!(
        (failed.step, failed.reason),
        (SendStep::Open, reason),
        "{failed:?}"
    );
    assert_ne!(setup.api.pushed_commit(), before);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
    let row = row_of(&stopped, &setup.api);
    assert!(row.is_pushed);
    assert_eq!((row.new_commits, row.title.as_str()), (1, COMMIT_MESSAGE));
    row
}

fn a_new_one_opens_once_you_look_again(setup: &Setup, answer: &str) {
    let deleted = ["branch", "-q", "-D", &setup.api.branch];
    git(setup.api.remote.path(), &deleted);
    setup.gh.remove("read");
    setup.gh.add("gh", answer, &[]);
    let new = [("pull/12", "pull/15"), (TITLE, COMMIT_MESSAGE)];
    setup.gh.add("gh", "open", &new);
    let new = [("pulls/12", "pulls/15"), ("pull/12", "pull/15")];
    setup.gh.add("gh", "read", &new);
    setup.gh.add("gh", "set-body", &[("\"12\"", "\"15\"")]);
    let done = setup.open();
    assert_eq!(done.pull_requests[0].url, NEW_API_URL);
    assert!(setup.api.is_pushed());
    assert!(!row_of(&done, &setup.api).has_new_work());
}

#[test]
fn a_merge_that_has_the_new_work_opens_nothing_and_ends_the_run() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    let later = FakeCli::new(Path::new(FAKE_CLI), "gh", &["read-merged", "find-none"]);
    setup.turn_hooks_on(&setup.api, "exit 0");
    let (from, to) = (later.program(), setup.gh.program());
    let (from, to) = (from.parent().unwrap(), to.parent().unwrap());
    let script = format!(
        "#!/bin/sh\n/bin/cp {from}/find-none.yaml {to}/find.yaml\n/usr/bin/sed \"s/{FIXTURE_COMMIT}/$(git rev-parse HEAD)/\" {from}/read-merged.yaml > {to}/read.yaml\n",
        from = from.display(),
        to = to.display(),
    );
    let hook = setup.api.path().join(".git/hooks/pre-push");
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, Permissions::from_mode(0o755)).unwrap();
    let done = setup.open();
    let row = row_of(&done, &setup.api);
    assert!(
        row.failed.is_none() && row.has_ended_with_nothing_new(),
        "{row:?}"
    );
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
}

#[test]
fn a_new_pull_request_that_fails_keeps_its_title() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    api_merges(&setup);
    check_ended(&setup);
    setup.gh.remove("open");
    let stopped = setup.open();
    assert_eq!(failure(&stopped, &setup.api).step, SendStep::Open);
    let row = row_of(&stopped, &setup.api);
    assert!(row.ended == MERGED && row.has_new_work());
    assert_eq!(row.title, COMMIT_MESSAGE);
    let new = [("pull/12", "pull/15"), (TITLE, COMMIT_MESSAGE)];
    setup.gh.add("gh", "open", &new);
    assert_eq!(setup.open().pull_requests[0].url, NEW_API_URL);
}

#[test]
fn a_host_that_doesnt_answer_doesnt_say_ended_or_stop_the_push() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    setup.gh.remove("read");
    let checked = check_ended(&setup);
    assert_eq!(row_of(&checked, &setup.api).ended, None);
    let done = setup.open();
    assert!(row_of(&done, &setup.api).failed.is_none());
    assert_eq!(done.pull_requests[0].url, API_URL);
    assert_eq!(done.pull_requests[0].commit, setup.api.pushed_commit());
}

#[test]
fn a_pull_request_tako_cant_find_or_read_opens_no_new_one() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    setup.gh.remove("read");
    setup.gh.remove("find");
    setup.gh.add("gh", "find-none", &[]);
    let stopped = setup.open();
    let failed = failure(&stopped, &setup.api);
    assert_eq!(
        (failed.step, failed.reason),
        (SendStep::Open, FailedStepReason::Command)
    );
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
}

#[test]
fn new_work_after_a_close_opens_a_new_pull_request() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    api_closes(&setup);
    assert_eq!(row_of(&check_ended(&setup), &setup.api).ended, CLOSED);
    let done = setup.open();
    assert_eq!(done.pull_requests[0].url, NEW_API_URL);
    assert_eq!(done.pull_requests[0].title, COMMIT_MESSAGE);
    let row = row_of(&done, &setup.api);
    assert!(row.ended.is_none() && !row.has_new_work());
}

#[test]
fn a_closed_pull_request_with_nothing_new_gets_no_new_one() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    api_closes(&setup);
    check_ended(&setup);
    git(&setup.api.worktree, &["clean", "-q", "-f"]);
    assert!(setup.row(&setup.api).has_ended_with_nothing_new());
    assert_eq!(setup.cant_open().reason, CantOpenReason::NoRepo);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
}

#[test]
fn a_closed_pull_request_that_opens_again_gets_the_new_work() {
    let setup = both_are_open();
    write_new_work(&setup, &setup.api);
    api_closes(&setup);
    check_ended(&setup);
    setup.gh.remove("read-closed");
    setup.gh.remove("read");
    setup.gh.remove("find-none");
    setup.gh.add("gh", "read", &[]);
    setup.gh.add("gh", "find", &[]);
    assert_eq!(setup.cant_open().reason, CantOpenReason::Revision);
    assert_eq!(setup.row(&setup.api).ended, None);
    assert_eq!(setup.open().pull_requests[0].url, API_URL);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
}

#[test]
fn a_merged_repo_with_nothing_new_stays_out_of_the_run() {
    let setup = Setup::with_a_summary();
    setup.leave_out(&setup.web);
    setup.open();
    setup.gh.add("gh", "find", &[]);
    write_new_work(&setup, &setup.api);
    api_merges(&setup);
    check_ended(&setup);
    git(&setup.api.worktree, &["clean", "-q", "-f"]);
    assert!(setup.row(&setup.api).has_ended_with_nothing_new());
    setup.edit(DraftChange::Include {
        worktree: setup.web.worktree.clone(),
        included: true,
    });
    let done = setup.open();
    assert_eq!(done.progress.len(), 1);
    assert_eq!(done.pull_requests.len(), 2);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
}
