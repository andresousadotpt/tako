use std::path::PathBuf;

use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::{
    Draft, DraftRepo, FailedStep, FailedStepReason, LfsServer, OpenedPullRequest, PossibleSecret,
    PullRequests, SendStep, SummaryCheck,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

pub const SAMPLE_SUMMARY: &str = "Sync writes now retry with backoff.\n\nOnly push() retries, up to 3 times. api reads an Idempotency-Key header.\n\nThe banner in web shows “Retrying…” while it waits.";

pub fn sample_pull_requests(session: &str, worktree_of: impl Fn(&str) -> PathBuf) -> PullRequests {
    let repo = |name: &str, title: &str, files: &[&str]| {
        sample_draft_repo(name, worktree_of(name), title, files)
    };
    let sync_files = [
        "src/sync/client.ts",
        "src/sync/client.test.ts",
        "src/sync/index.ts",
        "src/sync/mock.ts",
        "src/sync/retry.ts",
    ];
    let mut sync = repo(
        "sync-service",
        "Sync writes now retry with backoff",
        &sync_files,
    );
    sync.own_commits = Some(1);
    PullRequests {
        session: SessionId(session.to_string()),
        draft: Draft {
            revision: 1,
            summary: SAMPLE_SUMMARY.to_string(),
            order_reason: None,
            repos: vec![
                repo(
                    "api",
                    "Read the Idempotency-Key header",
                    &["routes/sync.ts"],
                ),
                sync,
                repo(
                    "web",
                    "Show “Retrying…” in SyncBanner",
                    &["src/components/SyncBanner.tsx"],
                ),
            ],
        },
        check: SummaryCheck::default(),
        sending: false,
        progress: Vec::new(),
        pull_requests: Vec::new(),
        ended: Vec::new(),
        host_checks: Vec::new(),
        left_worktrees: Vec::new(),
        merged_with_no_pr: Vec::new(),
    }
}

fn sample_draft_repo(name: &str, worktree: PathBuf, title: &str, files: &[&str]) -> DraftRepo {
    DraftRepo {
        worktree,
        repo: RepoId(format!("github.com/acme/{name}")),
        included: true,
        added_later: false,
        title: title.to_string(),
        commit_message: String::new(),
        branch: "tako/retry".to_string(),
        has_remote: true,
        remote_on_no_host: None,
        push_to: Some(format!("github.com/acme/{name}")),
        several_push_urls: false,
        lfs_server: LfsServer::None,
        host: Some("github.com".to_string()),
        project: Some(format!("acme/{name}")),
        host_type: Some(HostType::Github),
        base: Some("main".to_string()),
        worktree_revision: 1,
        files_to_commit: files.iter().map(ToString::to_string).collect(),
        more_files: 0,
        new_commits: 0,
        own_commits: Some(0),
        hooks_off: true,
        on_other_branch: false,
        is_as_tako_left_it: false,
        is_pushed: false,
        ended: None,
        failed: None,
    }
}

pub fn sample_failed_step(step: SendStep, reason: FailedStepReason, output: &str) -> FailedStep {
    FailedStep {
        step,
        reason,
        command: None,
        exit: None,
        output: output.to_string(),
        secrets: Vec::new(),
        more_secrets: 0,
        push_change: None,
    }
}

pub fn sample_opened(repo: &DraftRepo, number: u64) -> OpenedPullRequest {
    let project = repo.project.clone().unwrap_or_default();
    OpenedPullRequest {
        worktree: repo.worktree.clone(),
        repo: repo.repo.clone(),
        host_type: HostType::Github,
        number,
        url: format!("https://github.com/{project}/pull/{number}"),
        title: repo.title.clone(),
        base: "main".to_string(),
        branch: repo.branch.clone(),
        commit: "3f2a91c".to_string(),
        project,
    }
}

pub fn sample_secret(repo: &DraftRepo, id: &str) -> PossibleSecret {
    PossibleSecret {
        id: id.to_string(),
        repo: repo.repo.clone(),
        worktree: repo.worktree.clone(),
        path: "src/sync/client.test.ts".to_string(),
        line: 14,
        text: "const token = '[REDACTED]'".to_string(),
        commit: None,
    }
}
