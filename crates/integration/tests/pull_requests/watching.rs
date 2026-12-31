use std::thread::sleep;
use std::time::Instant;

use tako_protocol::types::{PullRequestsEnded, SessionStateChanged};
use tako_testkit::fake_cli::Call;

use super::*;

const OFTEN: Duration = Duration::from_millis(100);
const LONG_ENOUGH: Duration = Duration::from_secs(20);
pub const MERGED_AT: &str = "2026-12-21T10:00:00Z";
const HEADERS: &str = "headers:\n";
pub const GH_ETAG: &str = r#"\"5b1f0c2e\""#;
const GLAB_ETAG: &str = r#"W/\"5b1f0c2e\""#;

pub fn both_are_watched() -> Setup {
    let setup = Setup::that_polls_every(OFTEN);
    setup.write_summary();
    let setup = open_both(setup);
    setup.gh.add("gh", "read-not-modified", &[]);
    setup.glab.add("glab", "read-not-modified", &[]);
    setup
}

fn has_the_etag(call: &Call) -> bool {
    call.args
        .iter()
        .any(|arg| arg.starts_with("If-None-Match: "))
}

fn polls_with_the_etag(cli: &FakeCli) -> usize {
    cli.calls().iter().filter(|call| has_the_etag(call)).count()
}

pub fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < LONG_ENOUGH, "never: {what}");
        sleep(OFTEN / 2);
    }
}

pub fn is_merged_on_the_host(cli: &FakeCli, name: &str, etag: &str) {
    let with_the_etag = format!("    - \"--header\"\n    - \"If-None-Match: {etag}\"\n{HEADERS}");
    cli.remove("read-not-modified");
    cli.add(name, "read-merged", &[(HEADERS, &with_the_etag)]);
}

fn how_the_session_ended(setup: &Setup) -> Option<PullRequestsEnded> {
    let sessions = setup.viewer.list_sessions().unwrap().sessions;
    let mut found = sessions
        .into_iter()
        .filter(|summary| summary.session == *setup.session());
    found.next().unwrap().pull_requests_ended
}

fn next_end(setup: &Setup) -> PullRequestsEnded {
    let ended = |found: &Notification| {
        let is_state = found.method == method::SESSION_STATE;
        is_state.then(|| params::<SessionStateChanged>(found).pull_requests_ended)?
    };
    ended(&setup.arms.next_where(|found| ended(found).is_some())).unwrap()
}

#[test]
fn an_open_pull_request_is_read_again_with_its_etag() {
    let setup = both_are_watched();
    wait_until("both ask with the ETag", || {
        polls_with_the_etag(&setup.gh) > 2 && polls_with_the_etag(&setup.glab) > 2
    });
    assert_eq!(row_of(&setup.get(), &setup.api).ended, None);
    assert_eq!(how_the_session_ended(&setup), None);
}

#[test]
fn a_merge_on_the_host_shows_without_a_question_from_the_app() {
    let setup = both_are_watched();
    wait_until("both ask with the ETag", || {
        polls_with_the_etag(&setup.gh) > 0 && polls_with_the_etag(&setup.glab) > 0
    });
    is_merged_on_the_host(&setup.gh, "gh", GH_ETAG);
    let merged = |found: &Notification| {
        found.method == method::PULL_REQUEST_CHANGED
            && row_of(&params(found), &setup.api).ended == MERGED
    };
    setup.arms.next_where(merged);
    assert_eq!(how_the_session_ended(&setup), None);

    is_merged_on_the_host(&setup.glab, "glab", GLAB_ETAG);
    let ended = next_end(&setup);
    assert_eq!(ended.how, PullRequestEnd::Merged);
    assert_eq!(ended.at.as_deref(), Some(MERGED_AT));
    assert_eq!(how_the_session_ended(&setup), Some(ended));
    sleep(OFTEN * 3);
    let polls = || polls_with_the_etag(&setup.gh) + polls_with_the_etag(&setup.glab);
    let after_the_merge = polls();
    sleep(OFTEN * 5);
    assert_eq!(polls(), after_the_merge);
}

#[test]
fn a_host_that_fails_is_asked_less_often_and_nothing_ends() {
    let setup = both_are_watched();
    wait_until("an ETag", || polls_with_the_etag(&setup.gh) > 0);
    setup.gh.remove("read-not-modified");
    let (gh, glab) = (setup.gh.calls().len(), setup.glab.calls().len());
    wait_until("20 more reads of the other host", || {
        setup.glab.calls().len() > glab + 20
    });
    let asked = setup.gh.calls().len() - gh;
    assert!((1..=8).contains(&asked), "asked {asked} times");
    assert_eq!(row_of(&setup.get(), &setup.api).ended, None);
}

#[test]
fn the_checks_of_each_open_pull_request_are_read_with_its_state() {
    let setup = both_are_watched();
    setup.gh.add("gh", "checks", &[]);
    let checks_of = |state: &PullRequests, url: &str| {
        let mut all = state.host_checks.iter();
        all.find(|checks| checks.url == url).cloned()
    };
    let next_checks = |url: &'static str| {
        let has_some = move |found: &Notification| {
            found.method == method::PULL_REQUEST_CHANGED && checks_of(&params(found), url).is_some()
        };
        checks_of(&params(&setup.arms.next_where(has_some)), url).unwrap()
    };
    let read = next_checks(API_URL);
    assert_eq!((read.total, read.done, read.failed), (4, 3, 2));
    let failed: Vec<&str> = read
        .first_failed
        .iter()
        .map(|one| one.name.as_str())
        .collect();
    assert_eq!(failed, ["lint", "docs"]);
    assert_eq!(checks_of(&setup.get(), WEB_URL), None);

    setup.glab.add("glab", "no-checks", &[]);
    assert_eq!(next_checks(WEB_URL).total, 0);

    is_merged_on_the_host(&setup.gh, "gh", GH_ETAG);
    let merged = |found: &Notification| {
        found.method == method::PULL_REQUEST_CHANGED
            && row_of(&params(found), &setup.api).ended == MERGED
    };
    let after = setup.arms.next_where(merged);
    assert_eq!(checks_of(&params(&after), API_URL), Some(read));
}
