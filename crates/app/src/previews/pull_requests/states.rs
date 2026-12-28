use std::env;

use tako_protocol::RpcError;
use tako_protocol::arm::NewWorktreeUpdate;
use tako_protocol::git_host::{HostNotReadyData, HostType, NotReadyReason};
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, CheckedSummary, DraftRepo, EndedPullRequest, FailedCheck,
    FailedStep, FailedStepReason, Finding, FindingKind, HostChecks, LfsServer, MergedWithNoPr,
    OpenedPullRequest, PossibleSecret, PullRequestEnd, PullRequests, PushChange, PushPlace,
    RemoteOnNoHost, RemotePlace, RepoProgress, SendStep, SummaryCheck,
};
use tako_protocol::session::{SubmoduleCommits, UncommittedWorktree};
use tako_protocol::storage::RepoId;
use tako_testkit::{sample_failed_step, sample_opened, sample_pull_requests, sample_secret};

use crate::previews::diff_story::{
    BANNER, CLIENT, MOCK, TEST, at_rest, entry, sync_files, tell, web_files,
};
use crate::previews::right_pane::*;
use crate::previews::*;

pub const API: usize = 0;
pub const SYNC_SERVICE: usize = 1;
pub const WEB_APP: usize = 2;
pub const FAILED_RUN: &str = "https://github.com/acme/api/actions/runs/2";

pub fn session() -> SessionId {
    SessionId(SAMPLE_SESSION.to_string())
}

pub fn sample() -> PullRequests {
    sample_pull_requests(SAMPLE_SESSION, sample_worktree_folder)
}

pub fn session_in_mode(mode: &str) -> Value {
    let repo = |name: &str| {
        json!({
            "repo": format!("github.com/acme/{name}"),
            "folder": sample_folder(name),
        })
    };
    json!({
        "session": SAMPLE_SESSION,
        "folders": [sample_folder(SYNC), sample_folder(WEB), sample_folder("api")],
        "repos": [repo(SYNC), repo(WEB), repo("api")],
        "mode": mode,
        "model": null,
        "arms": [sample_arm("writer", "codex", false)],
    })
}

pub fn three_repos() -> Arc<FakeTakod> {
    const ROUTE: &str = "routes/sync.ts";
    let api_files = json!([sample_changed_file(ROUTE, 6, 1)]);
    let takod = at_rest(&[
        sample_worktree("api", "writer", &api_files),
        sample_worktree(SYNC, "tester", &sync_files()),
        sample_worktree(WEB, "writer", &web_files()),
    ]);
    takod.set_reply(method::SESSION_GET, session_in_mode("ask"));
    let why = json!({
        "text": "Writes failed on flaky Wi-Fi, and a retry by hand sent some of them twice.",
        "repo": null,
        "from": "prompt",
    });
    let reads = "routes/sync.ts reads the Idempotency-Key header";
    let side_effects = vec![
        entry("api", Some(reads), &[ROUTE]),
        entry(WEB, Some("SyncBanner shows “Retrying…”"), &[BANNER]),
        entry(SYNC, Some("4 new tests, 1 changed mock"), &[TEST, MOCK]),
    ];
    tell(
        takod,
        vec![why],
        vec![entry(SYNC, None, &[CLIENT])],
        side_effects,
    )
}

fn failed(repo: usize, failed: FailedStep) -> PullRequests {
    let mut state = sample();
    state.draft.repos[repo].failed = Some(failed);
    state
}

pub fn no_summary() -> PullRequests {
    let mut state = sample();
    state.draft.summary = String::new();
    state
}

const SUMMARY: &str = "Sync writes now retry with backoff.\nEvery failed request retries up to 3 times.\nThe banner in web shows “Retrying…” while it waits.";
const FIXED_SUMMARY: &str = "Sync writes now retry with backoff.\nA failed push() retries up to 3 times.\nThe banner in web shows “Retrying…” while it waits.";

fn findings() -> Vec<Finding> {
    vec![
        Finding {
            kind: FindingKind::Wrong,
            title: "Not every request. Only push() retries.".to_string(),
            detail: "pull() is unchanged. See src/sync/client.ts line 42.".to_string(),
            sentence: Some("Every failed request retries up to 3 times.".to_string()),
            suggestion: Some("A failed push() retries up to 3 times.".to_string()),
        },
        Finding {
            kind: FindingKind::Missing,
            title: "the api change".to_string(),
            detail: "api now reads an Idempotency-Key header. Reviewers of api need to know."
                .to_string(),
            sentence: None,
            suggestion: Some("api reads an Idempotency-Key header.".to_string()),
        },
        Finding {
            kind: FindingKind::Right,
            title: "Backoff and the banner match the diff.".to_string(),
            detail: String::new(),
            sentence: None,
            suggestion: None,
        },
    ]
}

fn with_a_check(summary: &str, check: SummaryCheck) -> PullRequests {
    let mut state = sample();
    state.draft.summary = summary.to_string();
    state.check = check;
    state
}

fn result(summary: &str, findings: Vec<Finding>) -> SummaryCheck {
    SummaryCheck {
        result: Some(CheckedSummary {
            summary: summary.to_string(),
            files_changed: false,
            findings,
        }),
        ..SummaryCheck::default()
    }
}

pub fn not_checked_yet() -> PullRequests {
    with_a_check(SUMMARY, SummaryCheck::default())
}

pub fn check_runs() -> PullRequests {
    let running = SummaryCheck {
        is_running: true,
        ..SummaryCheck::default()
    };
    with_a_check(SUMMARY, running)
}

pub fn check_found_something() -> PullRequests {
    let mut state = with_a_check(SUMMARY, result(SUMMARY, findings()));
    let reason = "api first: the server must accept the header before the client sends it.";
    state.draft.order_reason = Some(reason.to_string());
    state
}

pub fn fixed_after_the_check() -> PullRequests {
    with_a_check(FIXED_SUMMARY, result(SUMMARY, findings()))
}

pub fn nothing_to_fix() -> PullRequests {
    with_a_check(FIXED_SUMMARY, result(FIXED_SUMMARY, Vec::new()))
}

pub fn files_changed_after_the_check() -> PullRequests {
    let mut state = nothing_to_fix();
    if let Some(result) = &mut state.check.result {
        result.files_changed = true;
    }
    state
}

pub fn check_gave_no_result() -> PullRequests {
    let failed = SummaryCheck {
        has_failed: true,
        ..SummaryCheck::default()
    };
    with_a_check(SUMMARY, failed)
}

pub fn agent_cant_check() -> PullRequests {
    let not_offered = SummaryCheck {
        cant_check: Some("OpenCode".to_string()),
        ..SummaryCheck::default()
    };
    with_a_check(SUMMARY, not_offered)
}

pub fn no_repo_is_checked() -> PullRequests {
    let mut state = sample();
    for repo in &mut state.draft.repos {
        repo.included = false;
    }
    state
}

pub fn on_another_branch() -> PullRequests {
    let mut state = sample();
    state.draft.repos[SYNC_SERVICE].on_other_branch = true;
    state
}

pub fn several_push_urls() -> PullRequests {
    let mut state = sample();
    state.draft.repos[SYNC_SERVICE].several_push_urls = true;
    state
}

pub fn to_another_project() -> PullRequests {
    let mut state = sample();
    let place = "github.com/your-name/sync-service".to_string();
    state.draft.repos[SYNC_SERVICE].push_to = Some(place);
    state
}

pub fn to_another_host() -> PullRequests {
    let mut state = sample();
    state.draft.repos[WEB_APP].push_to = Some("git.example.com/acme/web".to_string());
    state
}

fn with_web(change: impl FnOnce(&mut DraftRepo)) -> PullRequests {
    let mut state = sample();
    state.draft.repos[SYNC_SERVICE].own_commits = Some(0);
    change(&mut state.draft.repos[WEB_APP]);
    state
}

pub fn on_an_unknown_host() -> PullRequests {
    with_web(|web| {
        web.host = Some("git.example.com".to_string());
        web.push_to = Some("git.example.com/acme/web".to_string());
        web.host_type = None;
    })
}

pub fn on_another_kind_of_host() -> PullRequests {
    let mut state = on_an_unknown_host();
    let web = &mut state.draft.repos[WEB_APP];
    web.host_type = Some(HostType::Other);
    web.included = false;
    state
}

pub fn with_no_remote() -> PullRequests {
    with_web(|web| {
        web.has_remote = false;
        web.host = None;
        web.project = None;
        web.host_type = None;
        web.push_to = None;
        web.base = None;
        web.own_commits = None;
    })
}

pub fn on_no_git_host() -> PullRequests {
    let mut state = with_no_remote();
    let web = &mut state.draft.repos[WEB_APP];
    web.has_remote = true;
    web.remote_on_no_host = Some(RemoteOnNoHost {
        name: "origin".to_string(),
        goes_to: RemotePlace::Folder {
            path: env::home_dir().unwrap().join("backup/web.git"),
        },
    });
    state
}

pub fn from_an_unknown_large_files_server() -> PullRequests {
    let mut state = large_files_server_changed();
    let failed = state.draft.repos[SYNC_SERVICE].failed.as_mut().unwrap();
    failed.push_change.as_mut().unwrap().you_saw = None;
    state
}

pub fn to_an_unknown_large_files_server() -> PullRequests {
    let mut state = large_files_server_changed();
    let failed = state.draft.repos[SYNC_SERVICE].failed.as_mut().unwrap();
    failed.push_change.as_mut().unwrap().now.clear();
    state
}

pub fn api_and_web() -> PullRequests {
    let mut state = sample();
    state.draft.repos.remove(SYNC_SERVICE);
    state
}

pub fn web_is_on_gitlab() -> PullRequests {
    let mut state = api_and_web();
    let web = state.draft.repos.last_mut().unwrap();
    web.host = Some("gitlab.com".to_string());
    web.push_to = Some("gitlab.com/acme/web".to_string());
    web.host_type = Some(HostType::Gitlab);
    state
}

pub fn left_out_with_no_remote() -> PullRequests {
    let mut state = with_no_remote();
    state.draft.repos[WEB_APP].included = false;
    state
}

pub fn newer(mut state: PullRequests) -> PullRequests {
    state.draft.revision += 1;
    state
}

pub fn newer_changes() -> PullRequests {
    let mut state = newer(sample());
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.worktree_revision += 1;
    sync.files_to_commit.push("src/sync/queue.ts".to_string());
    state
}

fn half_pushed() -> PullRequests {
    let mut state = sample();
    for repo in &mut state.draft.repos {
        repo.files_to_commit.clear();
    }
    state.draft.repos[API].is_pushed = true;
    state
}

pub fn to_a_new_push_url() -> PullRequests {
    let mut state = half_pushed();
    let place = "git.example.com/acme/sync-service".to_string();
    state.draft.repos[SYNC_SERVICE].push_to = Some(place);
    state
}

fn with_large_files(mut state: PullRequests, server: LfsServer) -> PullRequests {
    state.draft.repos[SYNC_SERVICE].lfs_server = server;
    state
}

fn at(place: &str) -> LfsServer {
    LfsServer::Other {
        place: place.to_string(),
    }
}

pub fn large_files() -> PullRequests {
    let mut state = with_large_files(sample(), at("lfs.example.com/acme/sync-service"));
    state.draft.repos[SYNC_SERVICE].own_commits = Some(0);
    state
}

pub fn large_files_somewhere() -> PullRequests {
    let mut state = with_large_files(sample(), LfsServer::Unknown);
    state.draft.repos[SYNC_SERVICE].own_commits = Some(0);
    state
}

pub fn large_files_at_a_new_server() -> PullRequests {
    with_large_files(half_pushed(), at("files.example.com/acme/sync-service"))
}

fn place_changed(place: PushPlace, you_saw: &str, now: &str) -> PullRequests {
    let mut state = half_pushed();
    let mut step = sample_failed_step(SendStep::Push, FailedStepReason::Changed, "");
    step.push_change = Some(Box::new(PushChange {
        place,
        you_saw: Some(you_saw.to_string()),
        now: vec![now.to_string()],
    }));
    state.draft.repos[SYNC_SERVICE].failed = Some(step);
    state
}

pub fn push_url_changed() -> PullRequests {
    place_changed(
        PushPlace::PushUrl,
        "github.com/acme/sync-service",
        "git.example.com/acme/sync-service",
    )
}

pub fn large_files_server_changed() -> PullRequests {
    place_changed(
        PushPlace::LfsServer,
        "lfs.example.com/acme/sync-service",
        "files.example.com/acme/sync-service",
    )
}

pub fn not_ready(reason: NotReadyReason) -> RpcError {
    RpcError::host_not_ready(HostNotReadyData {
        reason,
        repo: None,
        host: Some("github.com".to_string()),
        host_type: Some(HostType::Github),
        base_remote: None,
        remotes: Vec::new(),
        output: None,
    })
}

pub fn gh_fails() -> RpcError {
    let output = "error connecting to api.github.com\ncheck your internet connection";
    RpcError::host_not_ready(HostNotReadyData {
        reason: NotReadyReason::CliFailed,
        repo: None,
        host: Some("github.com".to_string()),
        host_type: Some(HostType::Github),
        base_remote: Some("origin".to_string()),
        remotes: vec!["origin".to_string()],
        output: Some(output.to_string()),
    })
}

fn refused_for(secrets: Vec<PossibleSecret>) -> RpcError {
    RpcError::cant_open(CantOpenData {
        secrets,
        ..CantOpenData::because(CantOpenReason::Secret)
    })
}

fn secret_in(repo: &DraftRepo, path: &str, line: u32, text: &str) -> PossibleSecret {
    PossibleSecret {
        path: path.to_string(),
        line,
        text: text.to_string(),
        ..sample_secret(repo, path)
    }
}

pub fn one_possible_secret() -> RpcError {
    let secret = sample_secret(&sample().draft.repos[SYNC_SERVICE], "one");
    refused_for(vec![secret])
}

pub fn three_possible_secrets() -> RpcError {
    let repos = sample().draft.repos;
    let mut key = secret_in(
        &repos[SYNC_SERVICE],
        "src/sync/config.ts",
        3,
        "const key = '[REDACTED]'",
    );
    key.commit = Some("8b04e7d1c2".to_string());
    let header = "headers: { Authorization: '[REDACTED]' }";
    let secrets = vec![
        sample_secret(&repos[SYNC_SERVICE], "one"),
        key,
        secret_in(&repos[WEB_APP], "src/lib/api.ts", 9, header),
    ];
    refused_for(secrets)
}

fn done(repo: &DraftRepo, done: SendStep) -> RepoProgress {
    RepoProgress {
        worktree: repo.worktree.clone(),
        had_a_pull_request: false,
        had_ended: false,
        added_later: false,
        doing: None,
        done: Some(done),
    }
}

pub fn pushing() -> PullRequests {
    let mut state = half_pushed();
    state.sending = true;
    let repos = &state.draft.repos;
    state.progress = vec![
        done(&repos[API], SendStep::Push),
        RepoProgress {
            doing: Some(SendStep::Push),
            ..done(&repos[SYNC_SERVICE], SendStep::Commit)
        },
        done(&repos[WEB_APP], SendStep::Commit),
    ];
    state
}

pub fn changed_before_the_commit() -> PullRequests {
    let step = sample_failed_step(SendStep::Commit, FailedStepReason::Changed, "");
    let mut state = failed(SYNC_SERVICE, step);
    state.progress = vec![done(&state.draft.repos[API], SendStep::Commit)];
    state
}

pub fn commit_fails() -> PullRequests {
    let output = "error: gpg failed to sign the data\nfatal: failed to write commit object";
    let step = sample_failed_step(SendStep::Commit, FailedStepReason::Command, output);
    failed(
        SYNC_SERVICE,
        FailedStep {
            command: Some("git commit".to_string()),
            ..step
        },
    )
}

pub fn with_hidden_characters() -> PullRequests {
    let mut state = sample();
    state.draft.summary =
        "Uploads try again when the network drops.\nThey stop\u{200b} after 5 tries.".to_string();
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.branch = "tako/re\u{200b}try".to_string();
    sync.files_to_commit[0] = "src/sync/cli\u{3164}ent.ts".to_string();
    sync.title = "Try uploads\u{200b} again".to_string();
    state
}

pub fn hidden_characters_in_a_commit_message() -> PullRequests {
    let mut state = changes_to_push();
    let message = "Return 409 when\u{3164} the key was used before";
    state.draft.repos[API].commit_message = message.to_string();
    state
}

pub fn commit_fails_on_hidden_characters() -> PullRequests {
    let output = "error: bad path\nfatal: src/cli\u{3164}ent.ts";
    let step = sample_failed_step(SendStep::Commit, FailedStepReason::Command, output);
    failed(
        SYNC_SERVICE,
        FailedStep {
            command: Some("git com\u{200b}mit".to_string()),
            ..step
        },
    )
}

pub fn secret_in_the_new_commit() -> PullRequests {
    let mut secret = sample_secret(&sample().draft.repos[SYNC_SERVICE], "one");
    secret.commit = Some("3f2a91c0d4".to_string());
    let step = sample_failed_step(SendStep::Commit, FailedStepReason::Secret, "");
    failed(
        SYNC_SERVICE,
        FailedStep {
            secrets: vec![secret],
            ..step
        },
    )
}

pub fn push_rejected() -> PullRequests {
    let output = "! [rejected] tako/retry (non-fast-forward)";
    let step = sample_failed_step(SendStep::Push, FailedStepReason::Rejected, output);
    let mut state = half_pushed();
    state.draft.repos[SYNC_SERVICE].failed = Some(FailedStep {
        command: Some("git push origin tako/retry".to_string()),
        ..step
    });
    state
}

pub fn push_fails() -> PullRequests {
    let output = "fatal: unable to access 'https://github.com/acme/sync-service/'\nCould not resolve host: github.com";
    let step = sample_failed_step(SendStep::Push, FailedStepReason::Command, output);
    let mut state = half_pushed();
    state.draft.repos[SYNC_SERVICE].failed = Some(FailedStep {
        command: Some("git push origin tako/retry".to_string()),
        ..step
    });
    state
}

fn all_pushed(numbers: &[u64]) -> PullRequests {
    let mut state = half_pushed();
    for repo in &mut state.draft.repos {
        repo.is_pushed = true;
    }
    let repos = state.draft.repos.iter().zip(numbers);
    state.pull_requests = repos
        .map(|(repo, number)| sample_opened(repo, *number))
        .collect();
    state
}

pub fn second_pr_fails() -> PullRequests {
    let mut state = all_pushed(&[212]);
    let step = sample_failed_step(
        SendStep::Open,
        FailedStepReason::Command,
        "gh: HTTP 502: Bad Gateway",
    );
    state.draft.repos[SYNC_SERVICE].failed = Some(step);
    state
}

fn links_are_missing(output: &str, command: Option<&str>) -> PullRequests {
    let mut state = all_pushed(&[212, 88, 431]);
    let step = sample_failed_step(SendStep::Link, FailedStepReason::Command, output);
    state.draft.repos[SYNC_SERVICE].failed = Some(FailedStep {
        command: command.map(str::to_string),
        ..step
    });
    state
}

pub fn cant_link() -> PullRequests {
    links_are_missing("gh: HTTP 502: Bad Gateway", Some("gh api"))
}

pub fn cant_read_the_url() -> PullRequests {
    let url = "https://github.com/acme/sync-service/changes/88";
    let mut state = links_are_missing(url, None);
    state.pull_requests[SYNC_SERVICE].url = url.to_string();
    state
}

pub fn with_a_reason() -> PullRequests {
    with_takos_reason(sample())
}

pub fn opening_in_takos_order() -> PullRequests {
    let mut state = with_takos_reason(second_pr_fails());
    state.sending = true;
    state
}

fn with_takos_reason(mut state: PullRequests) -> PullRequests {
    let reason = "api first: the server must accept the header before the client sends it.";
    state.draft.order_reason = Some(reason.to_string());
    state
}

pub fn all_open() -> PullRequests {
    all_pushed(&[212, 88, 431])
}

pub fn changes_with_no_message() -> PullRequests {
    let mut state = all_open();
    let api = &mut state.draft.repos[API];
    api.files_to_commit = vec!["routes/sync.ts".to_string()];
    api.is_pushed = false;
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.new_commits = 2;
    sync.is_pushed = false;
    state
}

pub fn changes_to_push() -> PullRequests {
    let mut state = changes_with_no_message();
    let message = "Return 409 when the key was used before";
    state.draft.repos[API].commit_message = message.to_string();
    state
}

fn half_of_the_changes_pushed() -> PullRequests {
    let mut state = changes_to_push();
    let api = &mut state.draft.repos[API];
    api.files_to_commit.clear();
    api.commit_message.clear();
    api.is_pushed = true;
    let in_the_run = |repo: &DraftRepo, step| RepoProgress {
        had_a_pull_request: true,
        ..done(repo, step)
    };
    state.progress = vec![
        in_the_run(&state.draft.repos[API], SendStep::Push),
        in_the_run(&state.draft.repos[SYNC_SERVICE], SendStep::Commit),
    ];
    state
}

pub fn pushing_changes() -> PullRequests {
    let mut state = half_of_the_changes_pushed();
    state.sending = true;
    state.progress[1].doing = Some(SendStep::Push);
    state
}

pub fn changes_that_dont_push() -> PullRequests {
    let mut state = half_of_the_changes_pushed();
    state.draft.repos[SYNC_SERVICE].failed = push_fails().draft.repos[SYNC_SERVICE].failed.clone();
    state
}

pub fn web_is_left_out() -> PullRequests {
    let mut state = all_open();
    state.pull_requests.truncate(WEB_APP);
    let web = &mut state.draft.repos[WEB_APP];
    web.included = false;
    web.is_pushed = false;
    web.title = "Show a banner while a write retries".to_string();
    web.files_to_commit = ["src/Banner.tsx", "src/Banner.test.tsx"]
        .map(str::to_string)
        .to_vec();
    state
}

pub fn changes_with_web_left_out() -> PullRequests {
    let mut state = web_is_left_out();
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.new_commits = 2;
    sync.is_pushed = false;
    state
}

fn one_ended_and_one_open(how: PullRequestEnd) -> PullRequests {
    let mut state = changes_to_push();
    state.draft.repos[API].ended = Some(how);
    state
}

pub fn one_merged_and_one_open() -> PullRequests {
    one_ended_and_one_open(PullRequestEnd::Merged)
}

pub fn one_closed_and_one_open() -> PullRequests {
    one_ended_and_one_open(PullRequestEnd::Closed)
}

fn ended_during_the_push(how: PullRequestEnd, reason: FailedStepReason) -> PullRequests {
    let mut state = half_of_the_changes_pushed();
    state.progress[SYNC_SERVICE].done = Some(SendStep::Push);
    let api = &mut state.draft.repos[API];
    api.new_commits = 1;
    api.ended = Some(how);
    api.failed = Some(sample_failed_step(SendStep::Open, reason, ""));
    state.draft.repos[SYNC_SERVICE].new_commits = 0;
    state
}

pub fn merged_during_the_push() -> PullRequests {
    ended_during_the_push(PullRequestEnd::Merged, FailedStepReason::Merged)
}

pub fn closed_during_the_push() -> PullRequests {
    ended_during_the_push(PullRequestEnd::Closed, FailedStepReason::Closed)
}

pub fn every_one_is_merged() -> PullRequests {
    let mut state = one_merged_and_one_open();
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.new_commits = 0;
    sync.is_pushed = true;
    state
}

pub fn all_merged() -> PullRequests {
    let mut state = all_open();
    state.ended = state
        .pull_requests
        .iter()
        .map(|opened| EndedPullRequest {
            url: opened.url.clone(),
            how: PullRequestEnd::Merged,
            at: None,
        })
        .collect();
    state.draft.repos.clear();
    state.progress.clear();
    state
}

fn with_no_pr_in(repo: usize, mut state: PullRequests) -> PullRequests {
    let row = &all_open().draft.repos[repo];
    let had = |opened: &OpenedPullRequest| opened.worktree == row.worktree;
    let url = state.pull_requests.iter().find(|opened| had(opened));
    let url = url.expect("the repo had a PR").url.clone();
    state.ended.retain(|ended| ended.url != url);
    state.pull_requests.retain(|opened| !had(opened));
    state.merged_with_no_pr.push(MergedWithNoPr {
        worktree: row.worktree.clone(),
        repo: row.repo.clone(),
        base: "main".to_string(),
    });
    state
}

pub fn some_merged_with_no_pr() -> PullRequests {
    with_no_pr_in(SYNC_SERVICE, all_merged())
}

fn only_sync_merged_with_no_pr(mut state: PullRequests) -> PullRequests {
    let sync = all_open().draft.repos.swap_remove(SYNC_SERVICE);
    state
        .pull_requests
        .retain(|opened| opened.worktree == sync.worktree);
    with_no_pr_in(
        SYNC_SERVICE,
        PullRequests {
            ended: Vec::new(),
            ..state
        },
    )
}

pub fn one_merged_with_no_pr() -> PullRequests {
    only_sync_merged_with_no_pr(all_merged())
}

pub fn no_pr_and_an_env_file() -> PullRequests {
    only_sync_merged_with_no_pr(merged_with_an_env_file())
}

pub fn no_pr_and_changes() -> PullRequests {
    only_sync_merged_with_no_pr(merged_with_changes())
}

pub fn no_pr_and_submodule_commits() -> PullRequests {
    only_sync_merged_with_no_pr(merged_with_submodule_commits())
}

fn all_merged_but_left(change: impl FnOnce(&mut UncommittedWorktree)) -> PullRequests {
    let mut state = all_merged();
    let sync = &all_open().draft.repos[SYNC_SERVICE];
    let mut left = UncommittedWorktree {
        worktree: sync.worktree.clone(),
        repo: sync.repo.clone(),
        revision: 7,
        files: Vec::new(),
        more_files: 0,
        added: 0,
        removed: 0,
        ignored: vec![".env".to_string()],
        more_ignored: 0,
        submodules: Vec::new(),
    };
    change(&mut left);
    state.left_worktrees = vec![left];
    state
}

pub fn merged_with_an_env_file() -> PullRequests {
    all_merged_but_left(|_| {})
}

pub fn merged_with_changes() -> PullRequests {
    all_merged_but_left(|left| {
        left.files = vec!["src/sync/client.ts".to_string(), "README.md".to_string()];
        (left.added, left.removed) = (6, 2);
    })
}

pub fn merged_with_submodule_commits() -> PullRequests {
    all_merged_but_left(|left| {
        left.submodules = vec![SubmoduleCommits {
            path: "vendor/proto".to_string(),
            commits: 2,
        }];
    })
}

fn host_checks(total: u32, done: u32, failed: &[&str], more: usize) -> HostChecks {
    let first_failed = failed.iter().map(|name| FailedCheck {
        name: name.to_string(),
        url: Some(FAILED_RUN.to_string()),
    });
    HostChecks {
        url: String::new(),
        total,
        done,
        failed: u32::try_from(failed.len() + more).expect("a few checks"),
        first_failed: first_failed.collect(),
    }
}

fn all_open_with(checks: [HostChecks; 3]) -> PullRequests {
    let mut state = all_open();
    let of_each = state.pull_requests.iter().zip(checks);
    state.host_checks = of_each
        .map(|(opened, checks)| HostChecks {
            url: opened.url.clone(),
            ..checks
        })
        .collect();
    state
}

pub fn checks_pass_and_run() -> PullRequests {
    all_open_with([
        host_checks(4, 4, &[], 0),
        host_checks(5, 2, &[], 0),
        host_checks(0, 0, &[], 0),
    ])
}

pub fn checks_fail() -> PullRequests {
    const FIVE: [&str; 5] = [
        "Unit tests",
        "Types",
        "Build on Linux",
        "Build on macOS",
        "End to end",
    ];
    all_open_with([
        host_checks(4, 4, &["Lint"], 0),
        host_checks(9, 9, &FIVE, 2),
        host_checks(0, 0, &[], 0),
    ])
}

pub fn two_merged_and_one_closed() -> PullRequests {
    let mut state = all_open_with([
        host_checks(4, 4, &[], 0),
        host_checks(5, 5, &[], 0),
        host_checks(2, 2, &["Build"], 0),
    ]);
    let hows = [
        PullRequestEnd::Merged,
        PullRequestEnd::Merged,
        PullRequestEnd::Closed,
    ];
    let ended = state.pull_requests.iter().zip(hows);
    state.ended = ended
        .map(|(opened, how)| EndedPullRequest {
            url: opened.url.clone(),
            how,
            at: Some(jiff::Timestamp::now().to_string()),
        })
        .collect();
    state
}

pub fn go_on_after_a_merge(is_newest: bool, had_a_pull_request: bool) -> [Value; 2] {
    let new = NewWorktreeUpdate {
        repo: RepoId(SYNC.to_string()),
        base: "main".to_string(),
        is_newest,
        had_a_pull_request,
    };
    let yours = json!({
        "sessionUpdate": "user_message_chunk",
        "content": {"type": "text", "text": "Also retry when you delete a file."},
    });
    [yours, new.to_update()]
}

pub fn every_step_is_done(takod: &FakeTakod) {
    let task = tako_testkit::sample_loop_with_every_step_done();
    let changed = json!({"session": session(), "task": task});
    takod.notify_app(method::TASK_CHANGED, Some(changed));
}

pub fn the_tester_says(words: &str, takod: &FakeTakod) {
    let ended =
        json!({"is": "ended", "how": "done", "files_read": 0, "changed": null, "says": words});
    let row = json!({
        "turn": 1, "at": "2026-12-28T12:16:00Z", "arm": "tester-1", "arm_file": "tester",
        "name": "Tester", "repos": [], "actions": 4, "state": ended,
    });
    let changed = json!({"session": session(), "row": row});
    takod.notify_app(method::ACTIVITY_CHANGED, Some(changed));
}
