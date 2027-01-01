use tako_integration::git::new_repo;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmStartParams;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::{PullRequestReading, ReadPullRequest};
use tako_protocol::session::{SessionDeleteParams, SessionInfo};
use tako_protocol::story::{DiffStory, WhyFrom};
use tako_protocol::worktree::{Watching, Worktree};

use super::watching::wait_until;
use super::*;

const OFTEN: Duration = Duration::from_millis(100);
const NEVER: Duration = Duration::from_secs(3600);
const HEAD_IN_THE_SAMPLE: &str = "9f2c4e1b7a3d5c6e8f0a1b2c3d4e5f6a7b8c9d0e";
const BASE_IN_THE_SAMPLE: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
const GITHUB_REFERENCE: &str = "refs/pull/12/head";
const GITLAB_REFERENCE: &str = "refs/merge-requests/12/head";

struct Theirs {
    clone: tempfile::TempDir,
    reference: &'static str,
    base: String,
}

impl Theirs {
    fn push_to(repo: &Repo, reference: &'static str) -> Theirs {
        let clone = tempfile::tempdir().unwrap();
        let remote = repo.remote.path().to_string_lossy().into_owned();
        git(clone.path(), &["clone", "-q", "-b", "main", &remote, "."]);
        let theirs = Theirs {
            base: git(clone.path(), &["rev-parse", "HEAD"]),
            clone,
            reference,
        };
        theirs.git(&["checkout", "-q", "-b", "fix"]);
        theirs.write("client.rs", "fn retry() {}\n");
        theirs.write("index.rs", "fn main() { retry(); }\n");
        theirs.commit_and_push("Fix");
        theirs
    }

    fn git(&self, args: &[&str]) -> String {
        git(self.clone.path(), args)
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.clone.path().join(path), text).unwrap();
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "--all"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn commit_and_push(&self, message: &str) {
        self.commit(message);
        self.push(self.reference);
    }

    fn push(&self, reference: &str) {
        self.git(&["push", "-q", "-f", "origin", &format!("HEAD:{reference}")]);
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "fix"])
    }

    fn main_moves_on(&self) -> String {
        self.git(&["checkout", "-q", "main"]);
        self.write("other.rs", "fn other() {}\n");
        self.commit("Main moves on");
        self.push("refs/heads/main");
        let main = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "fix"]);
        main
    }

    fn merge(&self) {
        self.git(&["checkout", "-q", "main"]);
        self.git(&["merge", "-q", "--no-ff", "-m", "Merge", "fix"]);
        self.push("refs/heads/main");
    }

    fn show_on(&self, cli: &FakeCli, name: &str, fixture: &str, base: &str) {
        let head = self.head();
        let changes = [
            (HEAD_IN_THE_SAMPLE, head.as_str()),
            (BASE_IN_THE_SAMPLE, base),
        ];
        cli.add(name, fixture, &changes);
    }
}

struct Reader {
    takod: TestTakod,
    app: Client,
    repo: Repo,
    theirs: Theirs,
    gh: FakeCli,
    glab: FakeCli,
    _git: TestGit,
}

impl Reader {
    fn of_github() -> Reader {
        let reader = Reader::with("git@github.com:acme/api.git", GITHUB_REFERENCE);
        reader
            .theirs
            .show_on(&reader.gh, "gh", "read", &reader.theirs.base);
        reader
    }

    fn with(url: &str, reference: &'static str) -> Reader {
        Reader::that_looks_every(OFTEN, url, reference)
    }

    fn that_looks_every(time: Duration, url: &str, reference: &'static str) -> Reader {
        let repo = Repo::new("api", url);
        let as_on_a_host = ["config", "uploadpack.allowAnySHA1InWant", "true"];
        git(repo.remote.path(), &as_on_a_host);
        let theirs = Theirs::push_to(&repo, reference);
        let gh = FakeCli::new(Path::new(FAKE_CLI), "gh", &["sign-in"]);
        let glab = FakeCli::new(Path::new(FAKE_CLI), "glab", &["sign-in"]);
        let test_git = TestGit::new();
        let home = Arc::new(TempHome::new());
        let writer = FakeAgent {
            name: "writer",
            script: ONE_TURN,
            extra: "",
        };
        write_agents(home.path(), Path::new(FAKE_AGENT), &[writer]);
        let takod = TestTakod::start_shared(home, |config| {
            config.shipped_agents = Vec::new();
            config.app_rule = AppRule::ThisProcess;
            config.git = test_git.program();
            config.gh = gh.program();
            config.glab = glab.program();
            config.poll_pull_requests_every = time;
        });
        let app = takod.connect_as(ClientKind::Test);
        Reader {
            takod,
            app,
            repo,
            theirs,
            gh,
            glab,
            _git: test_git,
        }
    }

    fn knows_the_folder(&self) {
        self.app.open_session(vec![self.repo.path()]).unwrap();
        wait_until("tako knows the repo", || {
            !self.app.list_repos().unwrap().repos.is_empty()
        });
    }

    fn start(&self, url: &str) -> SessionId {
        let link = PullRequestLink::parse(url).unwrap();
        self.app.read_pull_request(&link).unwrap().session
    }

    fn info(&self, session: &SessionId) -> SessionInfo {
        self.app.get_session(session).unwrap()
    }

    fn reading(&self, session: &SessionId) -> PullRequestReading {
        self.info(session).pull_request.unwrap().reading
    }

    fn stops_at(&self, session: &SessionId) -> PullRequestReading {
        wait_until("the pull request stops loading", || {
            self.reading(session) != PullRequestReading::Loading
        });
        self.reading(session)
    }

    fn done(&self, session: &SessionId) -> ReadPullRequest {
        match self.stops_at(session) {
            PullRequestReading::Done { pull_request } => *pull_request,
            other => panic!("the pull request isn't read: {other:?}"),
        }
    }

    fn open(&self, url: &str) -> (SessionId, ReadPullRequest) {
        self.knows_the_folder();
        let session = self.start(url);
        let read = self.done(&session);
        (session, read)
    }

    fn change(&self, session: &SessionId) -> Worktree {
        let mut watched = self.app.watch_worktrees(Some(session)).unwrap().worktrees;
        assert_eq!(watched.len(), 1);
        watched.remove(0)
    }

    fn story(&self, session: &SessionId) -> DiffStory {
        self.app.diff_story(session).unwrap()
    }

    fn delete(&self, session: &SessionId) {
        let delete = SessionDeleteParams {
            session: session.clone(),
            discard: Vec::new(),
            delete_anyway: Vec::new(),
            end_terminals: Vec::new(),
        };
        self.app.delete_session(&delete).unwrap();
    }

    fn write_in(&self, session: &SessionId, folder: &Path) {
        let repos = self.info(session).repos;
        let its_id = repos.into_iter().find(|repo| repo.folder == folder);
        let start = ArmStartParams {
            session: session.clone(),
            repo: Some(its_id.unwrap().repo),
            agent: "writer".to_string(),
            prompt: "Write an example".to_string(),
            worktree_of: None,
            model: None,
            arm_file: None,
            open_file: None,
            learn: None,
        };
        self.app.start_arm(&start).unwrap();
        wait_until("the arm wrote its file", || {
            let is_done = self.info(session).arms.iter().all(|arm| !arm.in_turn);
            is_done && folder.join("client.rs").exists()
        });
    }

    fn kept_references(&self) -> Vec<String> {
        let list = ["for-each-ref", "--format=%(refname)", "refs/tako/pull"];
        let printed = git(&self.repo.path(), &list);
        printed.lines().map(str::to_string).collect()
    }
}

fn paths(change: &Worktree) -> Vec<&str> {
    change.files.iter().map(|file| file.path.as_str()).collect()
}

#[test]
fn a_link_opens_a_session_with_the_story_and_no_arm() {
    let reader = Reader::of_github();
    let before = git(&reader.repo.path(), &["for-each-ref", "refs/heads"]);
    let (session, read) = reader.open(&format!("{API_URL}/files"));
    assert_eq!(read.title, TITLE);
    assert_eq!(read.author.as_deref(), Some("sam"));
    assert_eq!((read.base.as_str(), read.new_commits), ("main", 0));
    assert_eq!(read.ended, None);
    let info = reader.info(&session);
    assert_eq!(info.title.shown(), Some(TITLE));
    assert_eq!(info.folders, [reader.repo.path()]);
    assert!(info.arms.is_empty());

    let change = reader.change(&session);
    assert_eq!(change.worktree, read.worktree);
    assert_eq!(change.watching, Watching::PullRequest);
    assert_eq!(paths(&change), ["client.rs", "index.rs"]);
    let story = reader.story(&session);
    let why = story.why.iter().map(|why| (why.text.as_str(), why.from));
    assert_eq!(why.collect::<Vec<_>>(), [(TITLE, WhyFrom::Title)]);
    assert_eq!(story.main[0].paths, ["client.rs"]);
    let diff = reader
        .app
        .file_diff(&session, &read.worktree, "client.rs")
        .unwrap();
    assert!(diff.patch.ends_with("+fn retry() {}\n"), "{}", diff.patch);

    assert!(!read.worktree.exists());
    let folder = reader.repo.path();
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    assert_eq!(git(&folder, &["for-each-ref", "refs/heads"]), before);
    assert_eq!(git(&folder, &["worktree", "list"]).lines().count(), 1);
}

#[test]
fn a_gitlab_link_opens_the_same_way() {
    let reader = Reader::with("git@gitlab.com:acme/api.git", GITLAB_REFERENCE);
    let base = &reader.theirs.base;
    reader.theirs.show_on(&reader.glab, "glab", "read", base);
    let (session, read) = reader.open(&format!("{WEB_URL}/diffs"));
    assert_eq!(read.author.as_deref(), Some("sam"));
    assert_eq!(paths(&reader.change(&session)), ["client.rs", "index.rs"]);
}

#[test]
fn a_merged_pull_request_still_shows_only_its_own_change() {
    let reader = Reader::with("git@github.com:acme/api.git", GITHUB_REFERENCE);
    let main_before_the_merge = reader.theirs.main_moves_on();
    reader.theirs.merge();
    reader
        .theirs
        .show_on(&reader.gh, "gh", "read-merged", &main_before_the_merge);
    let (session, read) = reader.open(API_URL);
    let ended = read.ended.unwrap();
    assert_eq!(ended.how, PullRequestEnd::Merged);
    assert_eq!(ended.at.as_deref(), Some("2026-12-21T10:00:00Z"));
    assert_eq!(paths(&reader.change(&session)), ["client.rs", "index.rs"]);
}

#[test]
fn new_commits_wait_until_you_show_them() {
    let reader = Reader::of_github();
    let (session, read) = reader.open(API_URL);
    let first = reader.change(&session);
    reader.theirs.write("two.rs", "fn two() {}\n");
    reader.theirs.commit_and_push("Two");
    reader.theirs.write("three.rs", "fn three() {}\n");
    reader.theirs.commit_and_push("Three");
    let base = reader.theirs.main_moves_on();
    reader.theirs.show_on(&reader.gh, "gh", "read", &base);
    wait_until("tako sees the new commits", || {
        reader.done(&session).new_commits == 2
    });
    assert_eq!(paths(&reader.change(&session)), paths(&first));

    reader.app.show_new_commits(&session).unwrap();
    assert_eq!(reader.done(&session).new_commits, 0);
    let now = reader.change(&session);
    assert_eq!(now.worktree, read.worktree);
    assert!(now.revision > first.revision);
    let expected = ["client.rs", "index.rs", "three.rs", "two.rs"];
    assert_eq!(paths(&now), expected);
}

#[test]
fn replaced_commits_wait_until_you_show_them() {
    let reader = Reader::of_github();
    let (session, _) = reader.open(API_URL);
    let first = reader.change(&session);
    reader.theirs.write("again.rs", "fn again() {}\n");
    reader.theirs.git(&["add", "--all"]);
    reader
        .theirs
        .git(&["commit", "-q", "--amend", "-m", "Again"]);
    reader.theirs.push(reader.theirs.reference);
    let base = &reader.theirs.base;
    reader.theirs.show_on(&reader.gh, "gh", "read", base);
    wait_until("tako sees the other commits", || {
        reader.done(&session).commits_replaced
    });
    assert_eq!(reader.done(&session).new_commits, 0);
    assert_eq!(paths(&reader.change(&session)), paths(&first));

    reader.app.show_new_commits(&session).unwrap();
    assert!(!reader.done(&session).commits_replaced);
    let expected = ["again.rs", "client.rs", "index.rs"];
    assert_eq!(paths(&reader.change(&session)), expected);
}

#[test]
fn a_fetch_that_fails_says_so_until_it_works() {
    let reader = Reader::of_github();
    let (session, _) = reader.open(API_URL);
    let first = reader.change(&session);
    reader.theirs.write("two.rs", "fn two() {}\n");
    reader.theirs.commit_and_push("Two");
    let remote = reader.repo.remote.path();
    let hidden = remote.with_extension("hidden");
    fs::rename(remote, &hidden).unwrap();
    let base = &reader.theirs.base;
    reader.theirs.show_on(&reader.gh, "gh", "read", base);
    wait_until("tako says that it can't fetch", || {
        reader.done(&session).fetch_failed.is_some()
    });
    let read = reader.done(&session);
    assert_eq!((read.new_commits, read.commits_replaced), (0, false));
    let why = read.fetch_failed.unwrap();
    assert!(
        why.contains("does not appear to be a git repository"),
        "{why}"
    );
    assert_eq!(paths(&reader.change(&session)), paths(&first));

    fs::rename(&hidden, remote).unwrap();
    wait_until("tako gets the new commit", || {
        reader.done(&session).new_commits == 1
    });
    assert_eq!(reader.done(&session).fetch_failed, None);
    assert_eq!(paths(&reader.change(&session)), paths(&first));
}

#[test]
fn reading_it_again_looks_for_new_commits_at_once() {
    let reader = Reader::that_looks_every(NEVER, "git@github.com:acme/api.git", GITHUB_REFERENCE);
    let base = &reader.theirs.base;
    reader.theirs.show_on(&reader.gh, "gh", "read", base);
    let (session, _) = reader.open(API_URL);
    reader.theirs.write("two.rs", "fn two() {}\n");
    reader.theirs.commit_and_push("Two");
    reader.theirs.show_on(&reader.gh, "gh", "read", base);
    reader.app.read_pull_request_again(&session, None).unwrap();
    wait_until("tako sees the new commit", || {
        reader.done(&session).new_commits == 1
    });
}

#[test]
fn new_commits_that_git_cant_read_keep_the_old_story() {
    let reader = Reader::of_github();
    let (session, _) = reader.open(API_URL);
    let first = reader.change(&session);
    reader.theirs.write("two.rs", "fn two() {}\n");
    reader.theirs.commit_and_push("Two");
    let base = &reader.theirs.base;
    reader.theirs.show_on(&reader.gh, "gh", "read", base);
    wait_until("tako sees the new commit", || {
        reader.done(&session).new_commits == 1
    });
    let git_folder = reader.repo.path().join(".git");
    let hidden = reader.repo.path().join("no-git");
    fs::rename(&git_folder, &hidden).unwrap();
    let error = rpc_error(reader.app.show_new_commits(&session));
    fs::rename(&hidden, &git_folder).unwrap();
    assert_eq!(error.code, code::GIT_FAILED);
    assert_eq!(reader.done(&session).new_commits, 1);
    assert_eq!(paths(&reader.change(&session)), paths(&first));

    reader.app.show_new_commits(&session).unwrap();
    assert_eq!(reader.done(&session).new_commits, 0);
    let expected = ["client.rs", "index.rs", "two.rs"];
    assert_eq!(paths(&reader.change(&session)), expected);
}

#[test]
fn a_merge_on_the_host_shows_and_the_story_stays() {
    let reader = Reader::of_github();
    let (session, _) = reader.open(API_URL);
    let before = reader.change(&session);
    reader.gh.remove("read");
    let base = &reader.theirs.base;
    reader.theirs.show_on(&reader.gh, "gh", "read-merged", base);
    wait_until("tako sees the merge", || {
        reader.done(&session).ended.is_some()
    });
    assert_eq!(paths(&reader.change(&session)), paths(&before));
}

#[test]
fn a_repo_tako_doesnt_know_waits_for_its_folder() {
    let reader = Reader::of_github();
    let session = reader.start(API_URL);
    assert_eq!(reader.stops_at(&session), PullRequestReading::NeedsAFolder);
    assert!(reader.gh.calls().is_empty());
    assert!(reader.info(&session).folders.is_empty());
    assert_eq!(reader.info(&session).scratch, None);
    assert!(!reader.takod.home().join("scratch").exists());

    let other = Repo::new("web", "git@github.com:acme/web.git");
    let choose = |folder| {
        let app = &reader.app;
        app.read_pull_request_again(&session, Some(folder)).unwrap();
        reader.stops_at(&session)
    };
    assert_eq!(choose(other.path()), PullRequestReading::NeedsAFolder);
    assert!(matches!(
        choose(reader.repo.path()),
        PullRequestReading::Done { .. }
    ));
    assert_eq!(reader.info(&session).folders, [reader.repo.path()]);
}

#[test]
fn a_signed_out_gh_waits_until_you_try_again() {
    let reader = Reader::of_github();
    reader.gh.remove("sign-in");
    reader.gh.add("gh", "signed-out", &[]);
    reader.knows_the_folder();
    let session = reader.start(API_URL);
    let PullRequestReading::NotReady { problem } = reader.stops_at(&session) else {
        panic!("gh isn't signed in");
    };
    assert_eq!(problem.reason, NotReadyReason::SignedOut);
    assert_eq!(problem.host_type, Some(HostType::Github));
    reader.gh.remove("signed-out");
    reader.gh.add("gh", "sign-in", &[]);
    let again = reader.app.read_pull_request_again(&session, None);
    again.unwrap();
    assert_eq!(reader.done(&session).title, TITLE);
}

#[test]
fn a_pull_request_the_host_cant_find_can_go_to_an_agent() {
    let reader = Reader::with("git@github.com:acme/api.git", GITHUB_REFERENCE);
    reader.gh.add("gh", "read-missing", &[]);
    reader.knows_the_folder();
    let session = reader.start(API_URL);
    assert_eq!(reader.stops_at(&session), PullRequestReading::NotFound);
    let ask = ErrorAskParams {
        source: ErrorSource::PullRequest {
            session: session.clone(),
        },
        shown: ShownError {
            message: "tako can't open pull request #12".to_string(),
            output: String::new(),
            at: "2026-12-21T10:00:00Z".to_string(),
        },
        folder: None,
    };
    let asked = reader.app.ask_about_error(&ask).unwrap();
    let text = reader.info(&asked.session).first_message.unwrap().text;
    assert!(text.contains(API_URL), "{text}");
}

#[test]
fn a_delete_forgets_the_commits_and_keeps_the_folder() {
    let reader = Reader::of_github();
    let (session, _) = reader.open(API_URL);
    assert_eq!(reader.kept_references().len(), 2);
    reader.delete(&session);
    assert!(reader.kept_references().is_empty());
    assert!(reader.repo.path().join("README.md").exists());
}

#[test]
fn an_arm_writes_in_a_plain_folder_next_to_the_story() {
    let reader = Reader::of_github();
    let (session, read) = reader.open(API_URL);
    let course = tempfile::tempdir().unwrap();
    let folder = course.path().to_path_buf();
    reader.app.add_folder(&session, folder.clone()).unwrap();
    wait_until("tako knows the folder", || {
        reader.info(&session).repos.len() == 2
    });
    assert_eq!(reader.info(&session).mode, PermissionMode::Ask);
    reader.write_in(&session, &folder);
    let shown = reader
        .app
        .watch_worktrees(Some(&session))
        .unwrap()
        .worktrees;
    let place = |place: &Path| {
        let mut shown = shown.iter();
        shown.find(|shown| shown.worktree == place).unwrap()
    };
    assert_eq!(shown.len(), 2);
    let theirs = place(&read.worktree);
    assert_eq!(theirs.since, None);
    assert_eq!(paths(theirs), ["client.rs", "index.rs"]);
    let yours = place(&folder);
    assert!(yours.since.is_some());
    assert_eq!(paths(yours), ["client.rs"]);
    let story = reader.story(&session);
    let in_the_story = |place: &Path| {
        let main = story.main.iter();
        main.filter(|entry| entry.worktree == place)
            .flat_map(|entry| entry.paths.iter().map(String::as_str))
            .collect::<Vec<&str>>()
    };
    assert_eq!(in_the_story(&read.worktree), ["client.rs"]);
    assert_eq!(in_the_story(&folder), ["client.rs"]);
    let files = reader.takod.home().join("sessions").join(&session.0);
    assert!(files.join("copies").is_dir());
    reader.delete(&session);
    assert!(!files.exists());
    assert!(reader.kept_references().is_empty());
    assert_eq!(
        fs::read_to_string(folder.join("client.rs")).unwrap(),
        "one\n"
    );
}

#[test]
fn a_plain_folder_isnt_a_place_to_read_a_pull_request() {
    let reader = Reader::of_github();
    let plain = new_repo();
    let folder = plain.path().to_path_buf();
    let upstream = ["remote", "add", "upstream", "git@github.com:acme/api.git"];
    git(&folder, &upstream);
    reader.app.open_session(vec![folder.clone()]).unwrap();
    wait_until("tako knows the folder", || {
        !reader.app.list_repos().unwrap().repos.is_empty()
    });
    let session = reader.start(API_URL);
    assert_eq!(reader.stops_at(&session), PullRequestReading::NeedsAFolder);
    let again = reader.app.read_pull_request_again(&session, Some(folder));
    again.unwrap();
    assert_eq!(reader.stops_at(&session), PullRequestReading::NeedsAFolder);
    assert_eq!(git(plain.path(), &["for-each-ref"]), "");
}

#[test]
fn a_link_takod_cant_read_opens_nothing() {
    let reader = Reader::with("git@github.com:acme/api.git", GITHUB_REFERENCE);
    let before = reader.app.list_sessions().unwrap().sessions.len();
    let link = PullRequestLink {
        project: "--upload-pack=x".to_string(),
        ..PullRequestLink::parse(API_URL).unwrap()
    };
    let error = rpc_error(reader.app.read_pull_request(&link));
    assert_eq!(error.code, code::INVALID_PARAMS);
    let after = reader.app.list_sessions().unwrap().sessions.len();
    assert_eq!(after, before);
    assert!(reader.takod.home().is_dir());
}
