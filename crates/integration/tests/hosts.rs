use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use tako_protocol::git_host::HostType;
use takod::git_hosts::{
    CheckState, CliSetup, GitHost, HeadBranch, HostRepo, IssueQuery, IssueState, NewPullRequest,
    Polled, PullRequest, PullRequestId, PullRequestState, SignIn, driver,
};

const HOST: &str = "github.com";
const REPO: &str = "andresousadotpt/tako";
const CLOSED_PULL_REQUEST: u64 = 112;
const CLOSED_ISSUE: u64 = 38;
const MERGED_REPO: &str = "cli/cli";
const MERGED_PULL_REQUEST: u64 = 15386;
const MISSING: u64 = 999_999_999;
const FILE: &str = "test-hosts.md";
const TITLE: &str = "test: check the git host layer";
const BODY: &str = "`make test-hosts-write` opened this. It closes itself.";
const NEW_BODY: &str = "Changed by the test.\n\n- `code`, “quotes”, and a 🐙\n";
const REMARK: &str = "A comment on the pull request.";
const LINE_REMARK: &str = "A comment on a line.";

fn gh() -> PathBuf {
    env::split_paths(&env::var_os("PATH").unwrap())
        .map(|folder| folder.join("gh"))
        .find(|program| program.is_file())
        .expect("gh isn't installed")
}

fn github() -> Box<dyn GitHost + Send> {
    let setup = CliSetup::new(gh()).with_search_path(env::var_os("PATH").unwrap());
    driver(HostType::Github, setup).unwrap()
}

fn repo(path: &str) -> HostRepo {
    HostRepo::new(HOST, path).unwrap()
}

fn pull_request(path: &str, number: u64) -> PullRequestId {
    PullRequestId {
        repo: repo(path),
        number,
    }
}

fn read(github: &dyn GitHost, id: &PullRequestId) -> (PullRequest, String) {
    match github.read(id, None).unwrap() {
        Polled::Read { pull_request, etag } => (*pull_request, etag.expect("no ETag")),
        Polled::NotModified => panic!("nothing changed, with no ETag sent"),
    }
}

fn call_api(args: &[&str]) -> String {
    let output = Command::new(gh()).arg("api").args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

struct TestBranch {
    name: String,
    commit: String,
    opened: Option<u64>,
}

impl TestBranch {
    fn create() -> TestBranch {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let name = format!("test-hosts/{}", now.as_secs());
        let base = call_api(&[
            &format!("repos/{REPO}/git/ref/heads/main"),
            "--jq",
            ".object.sha",
        ]);
        call_api(&[
            &format!("repos/{REPO}/git/refs"),
            "-f",
            &format!("ref=refs/heads/{name}"),
            "-f",
            &format!("sha={base}"),
        ]);
        let mut branch = TestBranch {
            name,
            commit: base,
            opened: None,
        };
        branch.commit = branch.add_file();
        branch
    }

    fn add_file(&self) -> String {
        call_api(&[
            "--method",
            "PUT",
            &format!("repos/{REPO}/contents/{FILE}"),
            "-f",
            &format!("branch={}", self.name),
            "-f",
            &format!("message={TITLE} [skip ci]"),
            "-f",
            "content=b25lCg==",
            "--jq",
            ".commit.sha",
        ])
    }

    fn head(&self) -> HeadBranch {
        HeadBranch {
            repo: repo(REPO),
            branch: self.name.clone(),
        }
    }

    fn close(&self) {
        if let Some(number) = self.opened {
            call_api(&[
                "--method",
                "PATCH",
                &format!("repos/{REPO}/pulls/{number}"),
                "-f",
                "state=closed",
                "--silent",
            ]);
        }
    }
}

impl Drop for TestBranch {
    fn drop(&mut self) {
        self.close();
        call_api(&[
            "--method",
            "DELETE",
            &format!("repos/{REPO}/git/refs/heads/{}", self.name),
        ]);
    }
}

#[test]
#[ignore = "needs gh, signed in: run `make test-hosts`"]
fn reads_the_sign_in() {
    let sign_in = github().sign_in(HOST).unwrap();
    assert!(matches!(
        sign_in,
        SignIn::SignedIn {
            account: Some(_),
            ..
        }
    ));
}

#[test]
#[ignore = "needs gh, signed in: run `make test-hosts`"]
fn reads_a_closed_pull_request_with_its_checks_and_comments() {
    let github = github();
    let id = pull_request(REPO, CLOSED_PULL_REQUEST);
    let (found, etag) = read(&*github, &id);
    assert_eq!(found.id, id);
    assert_eq!(found.state, PullRequestState::Closed);
    assert_eq!(found.base, "main");
    assert!(!found.body.shown.is_empty());
    assert_eq!(github.read(&id, Some(&etag)).unwrap(), Polled::NotModified);

    let checks = github.checks(&id).unwrap();
    assert!(!checks.is_empty());
    assert!(checks.iter().all(|check| check.state == CheckState::Passed));
    assert!(!github.comments(&id).unwrap().is_empty());
}

#[test]
#[ignore = "needs gh, signed in: run `make test-hosts`"]
fn reads_a_merged_pull_request_and_a_missing_one() {
    let github = github();
    let merged = pull_request(MERGED_REPO, MERGED_PULL_REQUEST);
    assert_eq!(read(&*github, &merged).0.state, PullRequestState::Merged);

    let error = github
        .read(&pull_request(REPO, MISSING), None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("404"), "{error}");
}

#[test]
#[ignore = "needs gh, signed in: run `make test-hosts`"]
fn reads_issues() {
    let github = github();
    let issue = github.issue(&repo(REPO), CLOSED_ISSUE).unwrap();
    assert_eq!(issue.number, CLOSED_ISSUE);
    assert_eq!(issue.state, IssueState::Closed);

    let query = IssueQuery {
        state: Some(IssueState::Closed),
        search: Some("git host layer".to_string()),
        limit: 5,
    };
    let found = github.issues(&repo(REPO), &query).unwrap();
    assert!(found.iter().any(|issue| issue.number == CLOSED_ISSUE));
}

#[test]
#[ignore = "opens a pull request on tako's repo: run `make test-hosts-write`"]
fn writes_a_pull_request_and_closes_it() {
    let github = github();
    let mut branch = TestBranch::create();
    let head = branch.head();
    assert_eq!(github.find(&repo(REPO), &head).unwrap(), None);

    let opened = github
        .open(&NewPullRequest {
            repo: repo(REPO),
            base: "main".to_string(),
            head: head.clone(),
            commit: branch.commit.clone(),
            title: TITLE.to_string(),
            body: BODY.to_string(),
        })
        .unwrap();
    branch.opened = Some(opened.id.number);
    println!("opened {}", opened.url);
    assert_eq!(opened.id.repo, repo(REPO));

    let found = github.find(&repo(REPO), &head).unwrap().unwrap();
    assert_eq!(found, opened);
    let (first, etag) = read(&*github, &opened.id);
    assert_eq!(first, opened);

    github.set_body(&opened.id, NEW_BODY).unwrap();
    let changed = match github.read(&opened.id, Some(&etag)).unwrap() {
        Polled::Read { pull_request, .. } => pull_request,
        Polled::NotModified => panic!("the old ETag still counts after a change"),
    };
    assert_eq!(
        changed.body.exact_to_send_back().trim_end(),
        NEW_BODY.trim_end()
    );
    let checks = github.checks(&opened.id).unwrap();
    assert!(checks.iter().all(|check| check.state != CheckState::Failed));

    add_comments(opened.id.number, &branch.commit);
    let comments = github.comments(&opened.id).unwrap();
    let remark = comments.iter().find(|found| found.body == REMARK).unwrap();
    assert_eq!(remark.place, None);
    let on_line = comments
        .iter()
        .find(|found| found.body == LINE_REMARK)
        .unwrap();
    let place = on_line.place.as_ref().unwrap();
    assert_eq!((place.path.as_str(), place.line), (FILE, Some(1)));

    branch.close();
    let (closed, _) = read(&*github, &opened.id);
    assert_eq!(closed.state, PullRequestState::Closed);
    assert_eq!(github.find(&repo(REPO), &head).unwrap(), None);
}

fn add_comments(number: u64, commit: &str) {
    call_api(&[
        &format!("repos/{REPO}/issues/{number}/comments"),
        "-f",
        &format!("body={REMARK}"),
        "--silent",
    ]);
    call_api(&[
        &format!("repos/{REPO}/pulls/{number}/comments"),
        "-f",
        &format!("body={LINE_REMARK}"),
        "-f",
        &format!("commit_id={commit}"),
        "-f",
        &format!("path={FILE}"),
        "-F",
        "line=1",
        "-f",
        "side=RIGHT",
        "--silent",
    ]);
}
