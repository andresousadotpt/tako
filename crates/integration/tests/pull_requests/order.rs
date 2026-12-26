use tako_integration::terminals::wait_until;
use tako_protocol::worktree::GitFailedData;

use super::*;

fn web_first(setup: &Setup) -> DraftChange {
    DraftChange::Order {
        worktrees: vec![setup.web.worktree.clone(), setup.api.worktree.clone()],
    }
}

fn last_links(cli: &FakeCli, command: &str) -> String {
    text_sent(cli, command).pop().unwrap_or_default()
}

fn wait_for_the_new_links(setup: &Setup) {
    let of_api = format!("1. {WEB_URL}\n2. {API_URL} (this one)\n");
    let of_web = format!("1. {WEB_URL} (this one)\n2. {API_URL}\n");
    wait_until("the PRs to get your order", || {
        last_links(&setup.gh, "edit").contains(&of_api)
            && last_links(&setup.glab, "update").contains(&of_web)
    });
}

#[test]
fn a_move_after_the_prs_opened_changes_only_their_links() {
    let setup = both_are_open();
    let pushed = [&setup.api, &setup.web].map(Repo::pushed_commit);
    fs::write(setup.api.worktree.join("more.rs"), "two\n").unwrap();
    let state = setup.edit(web_first(&setup));
    assert!(!state.sending);
    let urls: Vec<&str> = state
        .pull_requests
        .iter()
        .map(|opened| opened.url.as_str())
        .collect();
    assert_eq!(urls, [WEB_URL, API_URL]);
    wait_for_the_new_links(&setup);
    assert_eq!([&setup.api, &setup.web].map(Repo::pushed_commit), pushed);
    assert_eq!(setup.row(&setup.api).files_to_commit, ["more.rs"]);
    assert_eq!(text_sent(&setup.gh, "create").len(), 1);
}

#[test]
fn a_move_before_the_prs_are_open_asks_no_host() {
    let setup = Setup::with_a_summary();
    setup.edit(web_first(&setup));
    setup.open();
    assert!(last_links(&setup.gh, "edit").contains(&format!("1. {WEB_URL}\n")));
    assert_eq!(text_sent(&setup.gh, "edit").len(), 1);
}

#[test]
fn links_a_host_refuses_after_a_move_can_be_added_again() {
    let setup = both_are_open();
    setup.gh.remove("set-body");
    setup.edit(web_first(&setup));
    let has_failed = || {
        let failed = setup.row(&setup.api).failed;
        failed.is_some_and(|failed| failed.step == SendStep::Link)
    };
    wait_until("the refused links", has_failed);
    assert_eq!(setup.row(&setup.web).failed, None);
    setup.gh.add("gh", "set-body", &[]);
    let done = setup.open();
    assert_eq!(row_of(&done, &setup.api).failed, None);
    wait_for_the_new_links(&setup);
}

#[test]
fn a_repo_git_cant_read_is_named_in_the_error() {
    let setup = Setup::with_a_summary();
    let repo = setup.row(&setup.api).repo;
    let index = git(&setup.api.worktree, &["rev-parse", "--git-path", "index"]);
    fs::write(setup.api.worktree.join(index.trim()), "not an index").unwrap();
    let error = setup.viewer.pull_requests(setup.session()).unwrap_err();
    let CallError::Rpc(error) = error else {
        panic!("{error}");
    };
    assert_eq!(error.code, code::GIT_FAILED);
    let data: GitFailedData = error.data_as().unwrap();
    assert_eq!(data.repo, Some(repo));
    assert!(data.command.is_some() && data.output.contains("index"));
}
