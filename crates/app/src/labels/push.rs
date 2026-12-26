use std::path::Path;

use tako_protocol::arm::{ArmId, NewWorktreeUpdate};
use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::{
    LfsServer, OpenedPullRequest, PullRequestEnd, PushPlace, RemoteOnNoHost, RemotePlace, SendStep,
};
use tako_terminal::visible;

use super::{home_path, listed};

pub const SUMMARY: &str = "summary";
pub const TITLE: &str = "title";
pub const COMMIT_MESSAGE: &str = "commit message";
pub const WRITE_IT_YOURSELF: &str = "Write the PR summary yourself";
pub const SAY_WHAT_CHANGED: &str =
    "Say what changed and why, in your words. tako checks it against the diff.";
pub const CHECK: &str = "Check";
pub const CHECK_AGAIN: &str = "Check again";
pub const TRY_AGAIN: &str = "Try again";
pub const STOP: &str = "Stop";
pub const FIX: &str = "Fix";
pub const ADD: &str = "Add";
pub const CHECKING: &str = "Checking your summary…";
pub const CHECK_IS_OPTIONAL: &str = "Optional. You can open the PRs without it.";
pub const CHECK_GAVE_NO_RESULT: &str = "The check gave no result.";
pub const YOU_CAN_STILL_OPEN_THE_PRS: &str = "You can still open the PRs.";
pub const MATCHES_THE_DIFF: &str = "Your summary matches the diff.";
pub const SUMMARY_CHANGED_SINCE_THE_CHECK: &str = "Your summary changed since the check.";
pub const FILES_CHANGED_SINCE_THE_CHECK: &str = "The files changed since the check.";
pub const NEEDS_PROTECTION: &str = "You can write it when System Integrity Protection is on.";
pub const ASK_ABOUT_THE_DIFF: &str = "Ask about the diff…";
pub const SUMMARY_TO_WRITE: &str = "PR summary to write";
pub const ASKS_IN_EVERY_MODE: &str = "Asks in every mode";
pub const HOOKS_ARE_OFF: &str = "Git hooks are off, because an arm can change them.";
pub const WRITE_THE_SUMMARY_FIRST: &str = "Write the PR summary first. It goes into every PR.";
pub const CHECK_A_REPO: &str = "Check at least one repo.";
pub const PROTECTION_IS_OFF: &str = "Pushes need System Integrity Protection, and it's off on this Mac. Without it, tako can't tell its own app from another program. Turn it on in macOS Recovery.";
pub const HOW_TO_TURN_IT_ON: &str = "How to turn it on ↗";
pub const SHOW_THE_CHANGES: &str = "Show the changes";
pub const REVIEW_AGAIN: &str = "Review again";
pub const PUSH_ANYWAY: &str = "Push anyway";
pub const COPY: &str = "Copy";
pub const COPY_COMMAND: &str = "Copy command";
pub const UNKNOWN_SERVER: &str = "unknown server";
pub const ITS_REMOTE_ISNT_ON_A_HOST: &str = "Its remote isn't on a git host.";
pub const INSTALL_IT: &str = "Install it, then try again. Your summary is saved.";
pub const RUN_IT_IN_A_TERMINAL: &str =
    "Run this in a terminal, then try again. Your summary is saved.";
pub const LARGE_FILES: &str =
    "Git LFS keeps large files on a server, and only links to them in git.";
pub const LINKS_ARE_MISSING: &str = "The PRs are open, but the links are missing";
pub const MERGE_IN_THIS_ORDER: &str = "Merge in this order";
pub const EACH_PR_LINKS_THE_OTHERS: &str = "Each PR links the others";

pub const COMMITTED: &str = "Committed";
pub const COMMITTED_NOT_PUSHED: &str = "Committed, not pushed yet";
pub const PUSHED: &str = "Pushed";
pub const CHANGED: &str = "Changed";
pub const CHANGED_SINCE_YOU_LOOKED: &str = "Changed since you looked";
const MERGED: &str = "Merged";
const CLOSED: &str = "Closed";
pub const OPEN: &str = "Open";
pub const NO_CHECKS: &str = "No checks";
pub const PR_MERGED: &str = "PR merged";
pub const PR_CLOSED: &str = "PR closed";
pub const PUSH_REJECTED: &str = "Push rejected";
pub const COMMIT_FAILED: &str = "Commit failed";
pub const LINKS_MISSING: &str = "Links missing";
pub const PUSH_FAILED: &str = "Push failed";
pub const NOT_PUSHED: &str = "Not pushed";
pub const IT_HAS_NO_REMOTE: &str = "It has no remote.";
pub const CHANGE: &str = "Change";
pub const PUSH_CHANGES: &str = "Push changes";
pub const CHANGES_TO_PUSH: &str = "Changes to push";
pub const PUSHING_CHANGES: &str = "Pushing changes…";
pub const THE_BOX_IS_THE_MESSAGE: &str = "The box is the commit message.";
pub const THE_BOX_IS_THE_MESSAGE_AND_THE_TITLE: &str =
    "The box is the commit message, and the title of the new PR.";
pub const YOU_LEFT_IT_OUT: &str = "You left it out. Check it to open a PR for it too.";
pub const EACH_PR_KEEPS_ITS_TEXT: &str = "Each PR keeps its own title and text.";
pub const EACH_PR_GETS_THE_WORK: &str = "Each PR gets the new work when its branch is pushed.";
pub const SOMETHING_ELSE: &str = "Something else";

const SHORT_COMMIT: usize = 7;

pub fn goes_on_in(new: &NewWorktreeUpdate, repo: &str, arm: &ArmId) -> String {
    let base = visible(&new.base);
    if !new.is_newest {
        return format!(
            "tako couldn't get the newest {base} of {repo}. {arm} starts from the one on your Mac."
        );
    }
    let merged = if new.had_a_pull_request {
        format!("{repo}'s PR is merged")
    } else {
        format!("{repo}'s changes are in {base}")
    };
    format!("{merged}, so {arm} works in a new worktree, from the newest {base}.")
}

pub fn cant_check_with(agent: &str) -> String {
    format!("{agent} has no Read only mode, so tako can't check with it.")
}

pub fn missing(what: &str) -> String {
    format!("Missing: {what}")
}

pub fn prs(count: usize) -> String {
    match count {
        0 => "PRs".to_string(),
        1 => "1 PR".to_string(),
        count => format!("{count} PRs"),
    }
}

pub fn open_prs(count: usize) -> String {
    format!("Open {}", prs(count))
}

pub fn open_more_prs(count: usize) -> String {
    match count {
        1 => "Open 1 more PR".to_string(),
        count => format!("Open {count} more PRs"),
    }
}

pub fn get_a_link(open_prs: &[String], new_prs: usize) -> String {
    let (prs, get) = match open_prs.len() {
        1 => ("PR", "gets"),
        _ => ("PRs", "get"),
    };
    let new_ones = if new_prs == 1 { "this one" } else { "these" };
    format!(
        "The {prs} of {} {get} a link to {new_ones}.",
        listed(open_prs)
    )
}

pub fn push_and_open(count: usize) -> String {
    format!("Push and open {}", prs(count))
}

pub fn push_and_open_question(count: usize) -> String {
    format!("{}?", push_and_open(count))
}

pub fn push_changes_question(count: usize) -> String {
    format!("{PUSH_CHANGES} to {}?", prs(count))
}

pub fn push_changes_and_open_question(open_prs: usize, new_prs: usize) -> String {
    let new_prs = match new_prs {
        1 => "1 new PR".to_string(),
        count => format!("{count} new PRs"),
    };
    format!("{PUSH_CHANGES} to {} and open {new_prs}?", prs(open_prs))
}

pub fn pushing_changes(count: usize) -> String {
    format!("Pushing changes to {}…", prs(count))
}

pub fn new_commits(count: u32) -> String {
    match count {
        1 => "1 new commit".to_string(),
        count => format!("{count} new commits"),
    }
}

pub fn goes_into(number: u64) -> String {
    format!("Goes into #{number}")
}

pub fn has_ended(number: u64, how: PullRequestEnd) -> String {
    format!("#{number} is {}", merged_or_closed(how))
}

pub fn has_ended_so_a_new_one_opens(number: u64, how: PullRequestEnd) -> String {
    format!("{}, so this opens a new PR", has_ended(number, how))
}

pub fn ended_after_you_looked(number: u64, how: PullRequestEnd) -> String {
    let ended = merged_or_closed(how);
    format!("#{number} was {ended} after you looked. Look again before you push.")
}

pub fn reopened_after_you_looked(number: u64) -> String {
    format!("#{number} was reopened after you looked. Look again before you push.")
}

pub fn ended_while_tako_pushed(repo: &str, how: PullRequestEnd) -> String {
    format!(
        "{repo}'s PR was {} while tako pushed",
        merged_or_closed(how)
    )
}

pub fn is_in_no_pr(branch: &str, commits: u32) -> String {
    let work = match commits {
        0 | 1 => "Your commit is".to_string(),
        count => format!("Your {count} commits are"),
    };
    let branch = visible(branch);
    format!("{work} on {branch}, but in no PR. Review again to open a new one.")
}

fn merged_or_closed(how: PullRequestEnd) -> &'static str {
    match how {
        PullRequestEnd::Merged => "merged",
        PullRequestEnd::Closed => "closed",
    }
}

pub fn have_nothing_new(repos: &[String]) -> String {
    let has = if repos.len() == 1 { "has" } else { "have" };
    format!("{} {has} nothing new.", listed(repos))
}

pub fn write_a_commit_message(repo: &str) -> String {
    format!("Write a commit message for {repo}, or uncheck {repo}.")
}

pub fn pr_ready(lines: &str) -> String {
    format!("PR ready · {lines}")
}

pub fn merged(when: Option<&str>) -> String {
    ended(PullRequestEnd::Merged, when)
}

pub fn ended(how: PullRequestEnd, when: Option<&str>) -> String {
    let how = match how {
        PullRequestEnd::Merged => MERGED,
        PullRequestEnd::Closed => CLOSED,
    };
    when.map_or_else(|| how.to_string(), |when| format!("{how} · {when}"))
}

pub fn number_and_branches(opened: &OpenedPullRequest) -> String {
    let OpenedPullRequest {
        project,
        number,
        branch,
        base,
        ..
    } = opened;
    format!("{project} #{number} · {branch} → {base}")
}

pub fn open_on(host: HostType) -> String {
    let host = match host {
        HostType::Github => "GitHub",
        HostType::Gitlab => "GitLab",
        HostType::Other => return with_an_arrow(OPEN),
    };
    with_an_arrow(&format!("Open on {host}"))
}

pub fn with_an_arrow(text: &str) -> String {
    format!("{text} ↗")
}

pub fn checks_passed(count: u32) -> String {
    format!("{count} {} passed", checks(count))
}

pub fn checks_done(done: u32, total: u32) -> String {
    format!("{done} of {total} {} done", checks(total))
}

pub fn checks_failed(failed: u32, total: u32) -> String {
    format!("{failed} of {total} {} failed", checks(total))
}

pub fn more_failed(count: u32) -> String {
    format!("{count} more failed")
}

fn checks(count: u32) -> &'static str {
    if count == 1 { "check" } else { "checks" }
}

pub fn to_approve(count: usize) -> String {
    format!("{} to approve", prs(count))
}

pub fn opening(count: usize) -> String {
    format!("Opening {}…", prs(count))
}

pub fn some_are_open(open: usize, count: usize) -> String {
    format!("{open} of {} open", prs(count))
}

pub fn where_it_goes(branch: &str, project: Option<&str>, base: Option<&str>) -> String {
    let branch = visible(branch);
    let to: Vec<String> = project.into_iter().chain(base).map(visible).collect();
    if to.is_empty() {
        return branch;
    }
    format!("{branch} → {}", to.join(" "))
}

pub fn files_to_commit(first: &str, count: usize) -> String {
    let first = visible(first);
    match count {
        1 => format!("1 file to commit: {first}"),
        count => format!("{count} files to commit: {first} and {} more", count - 1),
    }
}

pub fn the_branch_goes_to(place: &str) -> String {
    format!("The branch goes to {},", visible(place))
}

pub fn not_to(place: &str) -> String {
    format!("not {}", visible(place))
}

pub fn own_commits(count: u32, base: &str) -> String {
    let base = visible(base);
    match count {
        1 => format!("1 commit of yours isn't on {base} yet"),
        count => format!("{count} commits of yours aren't on {base} yet"),
    }
}

pub fn large_files(server: &LfsServer) -> Option<String> {
    match server {
        LfsServer::None => None,
        LfsServer::Other { place } => Some(format!(
            "Its large files (Git LFS) go to {}",
            visible(place)
        )),
        LfsServer::Unknown => {
            Some("tako can't tell which server gets its large files (Git LFS)".to_string())
        }
    }
}

pub fn is_working_in(arm: &str, repo: &str) -> String {
    format!(
        "{} is working in {repo}. Wait until it's done, or stop it.",
        with_a_capital(&visible(arm))
    )
}

pub fn with_a_capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    format!("{}{}", first.unwrap_or_default(), letters.as_str())
}

pub fn is_on_another_branch(repo: &str, branch: &str) -> String {
    let branch = visible(branch);
    format!("{repo}'s worktree isn't on {branch}. Switch it back, or uncheck {repo}.")
}

pub fn has_several_push_urls(repo: &str) -> String {
    format!("{repo} has more than one push URL. Keep one in git, or uncheck {repo}.")
}

pub fn look_again(repo: &str) -> String {
    format!(
        "{}. Look again before you push.",
        changed_after_you_looked(repo)
    )
}

pub fn changed_after_you_looked(what: &str) -> String {
    format!("{what} changed after you looked at it")
}

pub fn place_of(repo: &str, place: PushPlace) -> String {
    match place {
        PushPlace::PushUrl => format!("{repo}'s push URL"),
        PushPlace::LfsServer => format!("{repo}'s Git LFS server"),
    }
}

pub fn new_place(place: PushPlace) -> &'static str {
    match place {
        PushPlace::PushUrl => "New push URL",
        PushPlace::LfsServer => "New Git LFS server",
    }
}

pub fn nothing_went_there(place: PushPlace) -> &'static str {
    match place {
        PushPlace::PushUrl => "Nothing went to the new URL",
        PushPlace::LfsServer => "Nothing went to the new server",
    }
}

pub fn needs_a_cli(host_type: HostType) -> Option<String> {
    let cli = host_type.cli()?;
    let host = host_type.shown_name()?;
    Some(format!("tako needs {cli} to open pull requests on {host}"))
}

pub fn couldnt_check_your_login(host_type: HostType) -> Option<String> {
    let (cli, host) = (host_type.cli()?, host_type.shown_name()?);
    Some(format!("{cli} couldn't check your {host} login"))
}

pub fn what_runs(host: &str) -> String {
    format!("What runs {}?", visible(host))
}

pub fn cant_tell_the_host(repo: &str) -> String {
    format!("{repo}'s remote is on this host. tako can't tell if it's GitHub or GitLab.")
}

pub fn with_something_else(repo: &str) -> String {
    format!("With {SOMETHING_ELSE}, tako opens no PRs for {repo}.")
}

pub fn runs_on(host_type: HostType) -> &'static str {
    match host_type {
        HostType::Github => "GitHub Enterprise",
        HostType::Gitlab => "GitLab",
        HostType::Other => SOMETHING_ELSE,
    }
}

pub fn opens_no_prs_on(host: &str) -> String {
    format!("tako opens no PRs on {}.", visible(host))
}

pub fn has_no_remote(repo: &str) -> String {
    format!("{repo} has no remote")
}

pub fn add_a_remote(other_repos: usize) -> String {
    with_the_other_repos("Add one in git, then try again.", other_repos)
}

fn with_the_other_repos(what_to_do: &str, other_repos: usize) -> String {
    match other_repos {
        0 => what_to_do.to_string(),
        1 => format!("{what_to_do} Or open a PR only for the other repo."),
        count => format!("{what_to_do} Or open PRs only for the other {count} repos."),
    }
}

pub fn isnt_on_a_git_host(repo: &str) -> String {
    format!("{repo}'s remote isn't on a git host")
}

pub fn where_the_remote_goes(remote: &RemoteOnNoHost, home: Option<&Path>) -> Option<String> {
    let name = visible(&remote.name);
    match &remote.goes_to {
        RemotePlace::Folder { path } => {
            let path = visible(&home_path(path, home));
            Some(format!("{name} is a folder on your Mac: {path}"))
        }
        RemotePlace::Address { address } => Some(format!("{name} goes to {}", visible(address))),
        RemotePlace::Unknown => None,
    }
}

pub fn change_the_remote(other_repos: usize) -> String {
    with_the_other_repos("Change it in git, then try again.", other_repos)
}

pub fn couldnt_read(repo: &str) -> String {
    format!("tako couldn't read {repo}")
}

pub fn opens_a_merge_request(host: &str) -> String {
    format!("Opens a pull request (merge request) on {}", visible(host))
}

pub fn keeps_your_token_in_plain_text(cli: &str, host: &str) -> String {
    format!(
        "{cli} keeps your token for {} in a plain text file.",
        visible(host)
    )
}

pub fn move_it_to_the_keychain(command: &str) -> String {
    format!(
        "To move it to the Keychain, run {} in a terminal.",
        visible(command)
    )
}

pub fn leave_out(repo: &str) -> String {
    format!("Leave out {repo}")
}

pub fn how_to_install(cli: &str) -> String {
    format!("How to install {cli} ↗")
}

pub fn isnt_signed_in(cli: &str, host: &str) -> String {
    format!("{cli} isn't signed in to {}", visible(host))
}

pub fn possible_secret_in(place: &str) -> String {
    format!("Possible secret in {place}")
}

pub fn new_commit_of(repo: &str) -> String {
    format!("{repo}'s new commit")
}

pub fn possible_secrets(count: usize) -> String {
    match count {
        1 => "Possible secret".to_string(),
        count => format!("{count} possible secrets"),
    }
}

pub fn possible_secrets_in_repos(count: usize, repos: usize) -> String {
    let repos = match repos {
        1 => "1 repo".to_string(),
        repos => format!("{repos} repos"),
    };
    format!("{} in {repos}", possible_secrets(count))
}

pub fn place_of_a_secret(path: &str, line: u32, commit: Option<&str>) -> String {
    let path = visible(path);
    match commit {
        Some(commit) => {
            let short: String = commit.chars().take(SHORT_COMMIT).collect();
            format!("{path}, line {line}, in commit {short}")
        }
        None => format!("{path}, line {line}"),
    }
}

pub fn added_line(text: &str) -> String {
    format!("+ {}", visible(text))
}

pub fn what_to_do_with_secrets(count: usize, in_a_new_commit: bool) -> &'static str {
    match (count, in_a_new_commit) {
        (1, true) => "Take it out of the commit, or push if it isn't a secret.",
        (_, true) => "Take them out of the commit, or push if they aren't secrets.",
        (1, false) => "Remove it, or push if it isn't a secret.",
        (_, false) => "Remove them, or push if they aren't secrets.",
    }
}

pub fn someone_else_pushed(branch: &str, repo: &str) -> String {
    format!("Someone else pushed to {} in {repo}", visible(branch))
}

pub fn couldnt_commit(repo: &str) -> String {
    format!("tako couldn't commit in {repo}")
}

pub fn couldnt_push(repo: &str) -> String {
    format!("tako couldn't push {repo}")
}

pub fn didnt_open(repo: &str) -> String {
    format!("{repo}'s PR didn't open")
}

pub fn couldnt_add_the_links(repo: &str) -> String {
    format!("tako couldn't add the links to {repo}'s PR. Try again adds only the links.")
}

pub fn cant_read_the_url(repo: &str) -> String {
    format!("tako can't read the URL of {repo}'s PR, so it can't link it.")
}

pub fn goes_on_from(repo: &str) -> String {
    format!("Try again goes on from {repo}.")
}

pub fn are_pushed(branches: usize) -> String {
    match branches {
        1 => "The branch is pushed.".to_string(),
        2 => "Both branches are pushed.".to_string(),
        count => format!("All {count} branches are pushed."),
    }
}

pub fn no_pr_opens_until(branches: usize) -> String {
    match branches {
        1 => "No PR opens until the branch is pushed.".to_string(),
        2 => "No PR opens until both branches are pushed.".to_string(),
        count => format!("No PR opens until all {count} branches are pushed."),
    }
}

pub fn never_forces_a_push(pushed: &[String], waiting: &[String], no_pr_opened: bool) -> String {
    let mut facts = Vec::new();
    if !pushed.is_empty() {
        facts.push(format!("{} {} pushed", listed(pushed), is_or_are(pushed)));
    }
    if !waiting.is_empty() {
        let pushed_yet = if pushed.is_empty() {
            "pushed yet"
        } else {
            "yet"
        };
        facts.push(format!(
            "{} {}n't {pushed_yet}",
            listed(waiting),
            is_or_are(waiting)
        ));
    }
    if no_pr_opened {
        facts.push("no PR opened".to_string());
    }
    let never = "tako never forces a push.";
    let Some((last, before)) = facts.split_last() else {
        return never.to_string();
    };
    let facts = match before {
        [] if no_pr_opened => with_a_capital(last),
        [] => last.clone(),
        before => format!("{}, and {last}", before.join(", ")),
    };
    format!("{never} {facts}.")
}

fn is_or_are(names: &[String]) -> &'static str {
    if names.len() == 1 { "is" } else { "are" }
}

pub fn waits_for(repo: &str) -> String {
    format!("Waits for {repo}")
}

pub fn doing(step: SendStep) -> &'static str {
    match step {
        SendStep::Commit => "Committing…",
        SendStep::Push => "Pushing…",
        SendStep::Open => "Opening…",
        SendStep::Link => "Linking…",
    }
}

pub fn number_with_an_arrow(number: u64) -> String {
    format!("#{number} ↗")
}

pub fn you_saw(place: &str) -> String {
    format!("You saw  {}", visible(place))
}

pub fn now(place: &str) -> String {
    format!("Now      {}", visible(place))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_count_of_prs_is_in_the_words() {
        assert_eq!(push_and_open_question(3), "Push and open 3 PRs?");
        assert_eq!(push_and_open_question(1), "Push and open 1 PR?");
        assert_eq!(push_and_open_question(0), "Push and open PRs?");
    }

    #[test]
    fn new_work_after_a_merge_counts_the_open_and_the_new_prs() {
        let question = push_changes_and_open_question;
        assert_eq!(question(1, 1), "Push changes to 1 PR and open 1 new PR?");
        assert_eq!(question(2, 2), "Push changes to 2 PRs and open 2 new PRs?");
    }

    #[test]
    fn open_prs_get_a_link_to_the_new_ones() {
        assert_eq!(
            get_a_link(&names(&["api", "sync-service"]), 1),
            "The PRs of api and sync-service get a link to this one."
        );
        assert_eq!(
            get_a_link(&names(&["api"]), 2),
            "The PR of api gets a link to these."
        );
    }

    #[test]
    fn hidden_characters_show_in_every_name() {
        const NAME: &str = "re\u{200b}try";
        let elsewhere = LfsServer::Other {
            place: NAME.to_string(),
        };
        for shown in [
            where_it_goes(NAME, None, None),
            where_it_goes("main", Some(NAME), None),
            where_it_goes("main", None, Some(NAME)),
            files_to_commit(NAME, 1),
            files_to_commit(NAME, 2),
            the_branch_goes_to(NAME),
            not_to(NAME),
            own_commits(1, NAME),
            own_commits(2, NAME),
            large_files(&elsewhere).unwrap(),
            is_working_in(NAME, "api"),
            is_on_another_branch("api", NAME),
            is_in_no_pr(NAME, 1),
            what_runs(NAME),
            opens_no_prs_on(NAME),
            isnt_signed_in("gh", NAME),
            place_of_a_secret(NAME, 3, None),
            place_of_a_secret(NAME, 3, Some("3f2a91c0d4")),
            added_line(NAME),
            someone_else_pushed(NAME, "api"),
            you_saw(NAME),
            now(NAME),
        ] {
            assert!(shown.to_lowercase().contains("re<u+200b>try"), "{shown}");
        }
    }

    #[test]
    fn a_branch_says_where_it_goes() {
        let goes = where_it_goes("tako/retry", Some("acme/api"), Some("main"));
        assert_eq!(goes, "tako/retry → acme/api main");
        assert_eq!(where_it_goes("tako/retry", None, None), "tako/retry");
    }

    #[test]
    fn an_ended_pr_says_how_it_ended() {
        let (merged, closed) = (PullRequestEnd::Merged, PullRequestEnd::Closed);
        assert_eq!(has_ended(212, merged), "#212 is merged");
        assert_eq!(has_ended(212, closed), "#212 is closed");
        assert_eq!(
            has_ended_so_a_new_one_opens(212, closed),
            "#212 is closed, so this opens a new PR"
        );
    }

    #[test]
    fn a_rejected_push_says_what_is_pushed() {
        let api = names(&["api"]);
        let web = names(&["web"]);
        assert_eq!(
            never_forces_a_push(&api, &web, true),
            "tako never forces a push. api is pushed, web isn't yet, and no PR opened."
        );
        assert_eq!(
            never_forces_a_push(&[], &web, true),
            "tako never forces a push. web isn't pushed yet, and no PR opened."
        );
        assert_eq!(
            never_forces_a_push(&[], &[], true),
            "tako never forces a push. No PR opened."
        );
        assert_eq!(
            never_forces_a_push(&names(&["api", "web"]), &[], false),
            "tako never forces a push. api and web are pushed."
        );
    }
}
