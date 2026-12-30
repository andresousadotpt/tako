#![cfg(all(target_os = "macos", debug_assertions))]

mod clone;
mod github;
mod gitlab;
mod host;
mod throwaway;
mod work;

use std::env;

use tako_integration::your_programs::on_your_path;
use tako_protocol::pull_request::{OpenedPullRequest, PullRequestEnd};

use self::clone::{OnTheHost, SignedInGit, YourClone};
use self::github::Github;
use self::gitlab::Gitlab;
use self::host::RealHost;
use self::throwaway::Throwaway;
use self::work::{TITLE, Work};

const ORGANIZATION: &str = "TAKO_TEST_ORGANIZATION";
const WRITTEN_BY_THE_ARM: &str = "one\n";
const LINK_TO_A_LARGE_FILE: &str = "version https://git-lfs.github.com/spec/v1\n";

fn is_as_the_draft_said(opened: &OpenedPullRequest, repo: &str) {
    assert_eq!(opened.project, repo);
    assert_eq!(
        (opened.title.as_str(), opened.base.as_str()),
        (TITLE, "main")
    );
}

fn opens_and_merges(host: &dyn RealHost) {
    let git = SignedInGit::to(host);
    let mut throwaway = Throwaway::on(host);
    let repo = throwaway.create();
    let page = host.page(&repo);
    let clone = YourClone::pushed_to(&git, &page);
    let work = Work::by_an_arm_in(&clone, &git);
    let opened = work.push_and_open();
    is_as_the_draft_said(&opened, &repo);
    work.wait_for_the_checks_of(&opened);

    host.merge(&repo, opened.number, &opened.commit);
    work.wait_until_it_ended(PullRequestEnd::Merged);
    work.wait_until_the_worktree_is_gone();
    let merged = OnTheHost::read(&git, &page, "main");
    assert_eq!(merged.client, WRITTEN_BY_THE_ARM);
}

fn sends_a_large_file(host: &dyn RealHost) {
    on_your_path("git-lfs");
    let git = SignedInGit::to(host);
    let mut throwaway = Throwaway::on(host);
    let repo = throwaway.create();
    let page = host.page(&repo);
    let clone = YourClone::pushed_to(&git, &page);
    clone.keep_rust_files_in_git_lfs(&git);
    let work = Work::by_an_arm_in(&clone, &git);
    let opened = work.push_and_open();

    let pushed = OnTheHost::read(&git, &page, &opened.branch);
    let link = pushed.client_in_the_commit(&git);
    assert!(link.starts_with(LINK_TO_A_LARGE_FILE), "{link}");
    assert_eq!(pushed.client, WRITTEN_BY_THE_ARM);
}

fn opens_from_a_fork(host: &dyn RealHost) {
    let git = SignedInGit::to(host);
    let mut throwaway = Throwaway::on(host);
    let repo = throwaway.create();
    let clone = YourClone::pushed_to(&git, &host.page(&repo));
    let fork = host.page(&throwaway.fork(&repo));
    clone.push_to_a_fork(&git, &fork);
    let work = Work::by_an_arm_in(&clone, &git);
    let opened = work.push_and_open();
    is_as_the_draft_said(&opened, &repo);
    let pushed = OnTheHost::read(&git, &fork, &opened.branch);
    assert_eq!(pushed.client, WRITTEN_BY_THE_ARM);

    host.close(&repo, opened.number).unwrap();
    work.wait_until_it_ended(PullRequestEnd::Closed);
}

#[test]
#[ignore = "creates a private repo on GitHub: run `make test-hosts-push TESTS=github_merges`"]
fn github_merges_a_pull_request() {
    opens_and_merges(&Github::default());
}

#[test]
#[ignore = "creates a private repo on GitLab: run `make test-hosts-push TESTS=gitlab_merges`"]
fn gitlab_merges_a_merge_request() {
    opens_and_merges(&Gitlab);
}

#[test]
#[ignore = "creates a private repo on GitHub: run `make test-hosts-push TESTS=github_gets`"]
fn github_gets_a_large_file_from_git_lfs() {
    sends_a_large_file(&Github::default());
}

#[test]
#[ignore = "creates a private repo on GitLab: run `make test-hosts-push TESTS=gitlab_gets`"]
fn gitlab_gets_a_large_file_from_git_lfs() {
    sends_a_large_file(&Gitlab);
}

#[test]
#[ignore = "creates two private repos on GitHub: run `make test-hosts-push TESTS=github_opens`"]
fn github_opens_a_pull_request_from_a_fork() {
    let organization = env::var(ORGANIZATION);
    let organization = organization.unwrap_or_else(|_| {
        panic!("GitHub needs two owners for a fork. Set {ORGANIZATION} to an organization of yours")
    });
    opens_from_a_fork(&Github::in_an_organization(organization));
}

#[test]
#[ignore = "creates two private repos on GitLab: run `make test-hosts-push TESTS=gitlab_opens`"]
fn gitlab_opens_a_merge_request_from_a_fork() {
    opens_from_a_fork(&Gitlab);
}
