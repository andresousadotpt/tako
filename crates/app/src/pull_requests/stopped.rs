use std::collections::BTreeSet;
use std::env;
use std::path::PathBuf;

use tako_protocol::git_host::{HostNotReadyData, HostType};
use tako_protocol::pull_request::{
    DraftRepo, FailedStep, FailedStepReason, PossibleSecret, PullRequestEnd, PullRequests,
    PushChange, PushPlace, SendStep,
};
use tako_protocol::storage::RepoId;
use tako_protocol::worktree::GitFailedData;
use tako_terminal::{visible, visible_lines};

use crate::labels::push;
use crate::labels::task::NameOfRepo;
use crate::pull_requests::card::{
    Act, Block, Link, RepoMark, RepoRow, RepoState, SecretRow, Told, ToldTone,
};
use crate::pull_requests::flow::{Refusal, Secrets};
use crate::pull_requests::progress::{SoFar, is_open};
use crate::pull_requests::push_kind::repos_to_push;
use crate::pull_requests::{HOW_TO_INSTALL_GH, HOW_TO_INSTALL_GLAB};

const LAST_LINES: usize = 40;

pub fn refused(refusal: &Refusal, latest: &PullRequests, name_of: NameOfRepo) -> Option<Told> {
    let needs_you = Told {
        tone: ToldTone::NeedsYou,
        title: String::new(),
        blocks: Vec::new(),
        notes: Vec::new(),
        buttons: vec![Act::TryAgain],
        link: None,
    };
    match refusal {
        Refusal::CliMissing(data) => {
            let host_type = data.host_type?;
            let cli = host_type.cli()?;
            let address = if cli == "gh" {
                HOW_TO_INSTALL_GH
            } else {
                HOW_TO_INSTALL_GLAB
            };
            Some(Told {
                title: push::needs_a_cli(host_type)?,
                notes: vec![push::INSTALL_IT.to_string()],
                link: Some(Link {
                    text: push::how_to_install(cli),
                    address,
                }),
                ..needs_you
            })
        }
        Refusal::SignedOut(data) => Some(Told {
            title: push::isnt_signed_in(data.host_type?.cli()?, data.host.as_deref()?),
            blocks: vec![Block::Command(data.sign_in_command()?)],
            notes: vec![push::RUN_IT_IN_A_TERMINAL.to_string()],
            ..needs_you
        }),
        Refusal::CliFailed(data) => cli_failed(data, latest),
        Refusal::UnknownHost { repo, host } => {
            let name = name_of(repo);
            let worktree = worktree_of(repo, latest)?;
            let answers = [HostType::Github, HostType::Gitlab, HostType::Other];
            Some(Told {
                title: push::what_runs(host),
                notes: vec![
                    push::cant_tell_the_host(&name),
                    push::with_something_else(&name),
                ],
                buttons: answers
                    .map(|host_type| Act::PickTheHost {
                        worktree: worktree.clone(),
                        host_type,
                    })
                    .into_iter()
                    .chain([Act::Cancel])
                    .collect(),
                ..needs_you
            })
        }
        Refusal::GitFailed(data) => git_failed(data, latest, name_of),
        Refusal::NoRemote(repo) => {
            let others = other_repos(repo, latest);
            let name = name_of(repo);
            Some(Told {
                title: push::has_no_remote(&name),
                notes: vec![push::add_a_remote(others)],
                buttons: with_or_without(repo, name, others),
                ..needs_you
            })
        }
        Refusal::OnNoHost { repo, remote } => {
            let others = other_repos(repo, latest);
            let name = name_of(repo);
            let goes_to = push::where_the_remote_goes(remote, env::home_dir().as_deref());
            Some(Told {
                title: push::isnt_on_a_git_host(&name),
                notes: goes_to
                    .into_iter()
                    .chain([push::change_the_remote(others)])
                    .collect(),
                buttons: with_or_without(repo, name, others),
                ..needs_you
            })
        }
        Refusal::Secrets(secrets) => {
            let nothing_left = SoFar::of_the_next(latest).nothing_is_pushed();
            Some(possible_secrets(
                secrets,
                nothing_left.then_some("Nothing was committed or pushed."),
                InANewCommit::No,
                name_of,
            ))
        }
    }
}

fn worktree_of(repo: &RepoId, latest: &PullRequests) -> Option<PathBuf> {
    let mut drafted = latest.draft.repos.iter();
    let drafted = drafted.find(|drafted| drafted.repo == *repo)?;
    Some(drafted.worktree.clone())
}

fn other_repos(repo: &RepoId, latest: &PullRequests) -> usize {
    let others: BTreeSet<&RepoId> = repos_to_push(latest, &latest.draft)
        .into_iter()
        .map(|other| &other.repo)
        .filter(|other| *other != repo)
        .collect();
    others.len()
}

fn with_or_without(repo: &RepoId, name: String, other_repos: usize) -> Vec<Act> {
    let leave_out = (other_repos > 0).then(|| Act::LeaveOut {
        repo: repo.clone(),
        name,
    });
    [Act::TryAgain]
        .into_iter()
        .chain(leave_out)
        .chain([Act::Cancel])
        .collect()
}

fn git_failed(data: &GitFailedData, latest: &PullRequests, name_of: NameOfRepo) -> Option<Told> {
    let repo = data.repo.as_ref()?;
    let first_line = data.command.iter().cloned();
    let output = first_line.chain([data.output.trim().to_string()]);
    let ask_an_agent = worktree_of(repo, latest).map(|worktree| Act::AskAnAgent {
        worktree,
        output: output.collect::<Vec<String>>().join("\n"),
    });
    Some(Told {
        tone: ToldTone::Failed,
        title: push::couldnt_read(&name_of(repo)),
        blocks: vec![Block::Output {
            first: data.command.as_deref().map(visible),
            rest: last_lines(&data.output),
        }],
        notes: SoFar::of_the_next(latest)
            .nothing_was_pushed()
            .map(str::to_string)
            .into_iter()
            .collect(),
        buttons: [Act::TryAgain]
            .into_iter()
            .chain(ask_an_agent)
            .chain([Act::Cancel])
            .collect(),
        link: None,
    })
}

fn cli_failed(data: &HostNotReadyData, latest: &PullRequests) -> Option<Told> {
    let so_far = SoFar::of_the_next(latest);
    let to_push = repos_to_push(latest, &latest.draft);
    let command = data.check_command()?;
    let output = data.output.clone().unwrap_or_default();
    let worktree = data
        .repo
        .as_ref()
        .and_then(|repo| worktree_of(repo, latest))
        .or_else(|| Some(to_push.first()?.worktree.clone()))?;
    Some(Told {
        tone: ToldTone::Failed,
        title: push::couldnt_check_your_login(data.host_type?)?,
        blocks: vec![Block::Output {
            first: Some(visible(&command)),
            rest: last_lines(&output),
        }],
        notes: so_far
            .nothing_was_pushed()
            .map(str::to_string)
            .into_iter()
            .collect(),
        buttons: vec![
            Act::TryAgain,
            Act::AskAnAgent {
                worktree,
                output: format!("{command}\n{}", output.trim()),
            },
        ],
        link: None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InANewCommit {
    Yes,
    No,
}

fn possible_secrets(
    secrets: &Secrets,
    what_happened: Option<&str>,
    in_a_new_commit: InANewCommit,
    name_of: NameOfRepo,
) -> Told {
    let count = secrets.count();
    let is_new = in_a_new_commit == InANewCommit::Yes;
    let repos: BTreeSet<&RepoId> = secrets.shown.iter().map(|secret| &secret.repo).collect();
    let title = match (count, secrets.shown.first()) {
        (1, Some(only)) if is_new => {
            push::possible_secret_in(&push::new_commit_of(&name_of(&only.repo)))
        }
        (1, Some(only)) => push::possible_secret_in(&name_of(&only.repo)),
        _ => push::possible_secrets_in_repos(count, repos.len()),
    };
    let what_to_do = push::what_to_do_with_secrets(count, is_new);
    Told {
        tone: ToldTone::Failed,
        title,
        blocks: vec![Block::Secrets(
            secrets.shown.iter().map(secret_row).collect(),
        )],
        notes: vec![sentences(what_happened.into_iter().chain([what_to_do]))],
        buttons: vec![Act::Cancel, Act::PushAnyway(secrets.ids())],
        link: None,
    }
}

fn secret_row(secret: &PossibleSecret) -> SecretRow {
    SecretRow {
        repo: secret.repo.clone(),
        place: push::place_of_a_secret(&secret.path, secret.line, secret.commit.as_deref()),
        line: push::added_line(&secret.text),
    }
}

fn sentences<'a>(said: impl Iterator<Item = &'a str>) -> String {
    said.collect::<Vec<_>>().join(" ")
}

pub fn failed(
    repo: &DraftRepo,
    failed: &FailedStep,
    latest: &PullRequests,
    name_of: NameOfRepo,
) -> Told {
    Stopped {
        repo,
        failed,
        so_far: SoFar::of_the_run(latest),
        name: name_of(&repo.repo),
        name_of,
    }
    .told()
}

struct Stopped<'a> {
    repo: &'a DraftRepo,
    failed: &'a FailedStep,
    so_far: SoFar<'a>,
    name: String,
    name_of: NameOfRepo<'a>,
}

impl Stopped<'_> {
    fn told(&self) -> Told {
        match (self.failed.reason, self.failed.step) {
            (FailedStepReason::Changed, _) => match &self.failed.push_change {
                Some(change) => self.place_changed(change),
                None => self.changed(),
            },
            (FailedStepReason::Merged, _) => self.pr_ended(PullRequestEnd::Merged),
            (FailedStepReason::Closed, _) => self.pr_ended(PullRequestEnd::Closed),
            (FailedStepReason::Secret, _) => self.new_secrets(),
            (FailedStepReason::Rejected, _) => self.rejected(),
            (FailedStepReason::Command, SendStep::Commit) => self.couldnt_commit(),
            (FailedStepReason::Command, SendStep::Push) => self.couldnt_push(),
            (FailedStepReason::Command, SendStep::Open) => self.didnt_open(),
            (FailedStepReason::Command, SendStep::Link) => self.links_are_missing(),
        }
    }

    fn with_the_title(&self, title: String) -> Told {
        Told {
            tone: ToldTone::Failed,
            title,
            blocks: Vec::new(),
            notes: Vec::new(),
            buttons: Vec::new(),
            link: None,
        }
    }

    fn ask_an_agent(&self) -> Act {
        let command = self.failed.command.iter().map(String::as_str);
        let output = [self.failed.output.trim()];
        let output: Vec<&str> = command.chain(output).collect();
        Act::AskAnAgent {
            worktree: self.repo.worktree.clone(),
            output: output.join("\n"),
        }
    }

    fn output(&self) -> Block {
        Block::Output {
            first: self.failed.command.as_deref().map(visible),
            rest: last_lines(&self.failed.output),
        }
    }

    fn changed(&self) -> Told {
        let look = "Look at the new changes, then approve them.";
        Told {
            blocks: vec![Block::Repos(self.rows(said(push::CHANGED)))],
            notes: vec![sentences(
                self.so_far.nothing_was_pushed().into_iter().chain([look]),
            )],
            buttons: vec![
                Act::ShowTheChanges(self.repo.worktree.clone()),
                Act::ReviewAgain,
            ],
            ..self.with_the_title(push::changed_after_you_looked(&self.name))
        }
    }

    fn pr_ended(&self, how: PullRequestEnd) -> Told {
        let pr = self.so_far.latest.pull_request_of(&self.repo.worktree);
        let state = pr.map_or_else(
            || said(push::CHANGED),
            |pr| RepoState::Ended {
                number: pr.number,
                how,
            },
        );
        let note = push::is_in_no_pr(&self.repo.branch, self.repo.new_commits);
        Told {
            blocks: vec![Block::Repos(self.rows(state))],
            notes: vec![note],
            buttons: vec![Act::ReviewAgain, Act::Cancel],
            ..self.with_the_title(push::ended_while_tako_pushed(&self.name, how))
        }
    }

    fn place_changed(&self, change: &PushChange) -> Told {
        let place = push::place_of(&self.name, change.place);
        let nothing = push::nothing_went_there(change.place);
        let what_happened = if self.so_far.no_pr_opened() {
            format!("{nothing}, and no PR opened.")
        } else {
            format!("{nothing}.")
        };
        let unknown = (change.place == PushPlace::LfsServer).then_some(push::UNKNOWN_SERVER);
        let now = (!change.now.is_empty()).then(|| change.now.join(", "));
        let places = Block::Places {
            you_saw: change.you_saw.as_deref().or(unknown).map(push::you_saw),
            now: now.as_deref().or(unknown).map(push::now),
        };
        let rows = self.rows(said(push::new_place(change.place)));
        Told {
            blocks: vec![Block::Repos(rows), places],
            notes: vec![format!("{what_happened} An arm may have changed it.")],
            buttons: vec![Act::ReviewAgain, self.ask_an_agent()],
            ..self.with_the_title(push::changed_after_you_looked(&place))
        }
    }

    fn new_secrets(&self) -> Told {
        let secrets = Secrets {
            shown: self.failed.secrets.clone(),
            more: self.failed.more_secrets,
        };
        let nothing_left = self.so_far.nothing_is_pushed();
        possible_secrets(
            &secrets,
            nothing_left.then_some("Nothing was pushed."),
            InANewCommit::Yes,
            self.name_of,
        )
    }

    fn rejected(&self) -> Told {
        let others = |is_pushed: bool| -> Vec<String> {
            self.so_far
                .included()
                .filter(|repo| repo.worktree != self.repo.worktree)
                .filter(|repo| self.so_far.is_pushed(repo) == is_pushed)
                .map(|repo| (self.name_of)(&repo.repo))
                .collect()
        };
        let note =
            push::never_forces_a_push(&others(true), &others(false), self.so_far.no_pr_opened());
        Told {
            blocks: vec![self.output()],
            notes: vec![note],
            buttons: vec![self.ask_an_agent(), Act::TryAgain],
            ..self.with_the_title(push::someone_else_pushed(&self.repo.branch, &self.name))
        }
    }

    fn couldnt_commit(&self) -> Told {
        Told {
            blocks: vec![self.output()],
            notes: self
                .so_far
                .nothing_was_pushed()
                .map(str::to_string)
                .into_iter()
                .collect(),
            buttons: vec![self.ask_an_agent(), Act::TryAgain],
            ..self.with_the_title(push::couldnt_commit(&self.name))
        }
    }

    fn couldnt_push(&self) -> Told {
        let goes_on = push::goes_on_from(&self.name);
        let nothing = self.so_far.nothing_was_pushed();
        Told {
            blocks: vec![
                Block::Repos(self.rows(said(push::NOT_PUSHED))),
                self.output(),
            ],
            notes: vec![sentences(nothing.into_iter().chain([goes_on.as_str()]))],
            buttons: vec![Act::TryAgain, self.ask_an_agent()],
            ..self.with_the_title(push::couldnt_push(&self.name))
        }
    }

    fn didnt_open(&self) -> Told {
        let branches = self.so_far.included().count();
        let rows = self
            .so_far
            .included()
            .map(|repo| {
                let opened = self.so_far.latest.pull_request_of(&repo.worktree);
                let opened = opened.filter(|_| repo.ended.is_none());
                let (mark, state) = match opened {
                    _ if repo.worktree == self.repo.worktree => {
                        let last = last_line(&self.failed.output);
                        (RepoMark::Failed, RepoState::Output(last))
                    }
                    Some(opened) => (RepoMark::Done, is_open(opened)),
                    None => (RepoMark::Waits, self.waits()),
                };
                repo_row(repo, mark, state)
            })
            .collect();
        let note = [push::are_pushed(branches), push::goes_on_from(&self.name)];
        Told {
            blocks: vec![Block::Repos(rows)],
            notes: vec![sentences(note.iter().map(String::as_str))],
            buttons: vec![Act::TryAgain, self.ask_an_agent()],
            ..self.with_the_title(push::didnt_open(&self.name))
        }
    }

    fn links_are_missing(&self) -> Told {
        let rows = self.so_far.included().filter_map(|repo| {
            let opened = self.so_far.latest.pull_request_of(&repo.worktree)?;
            Some(repo_row(repo, RepoMark::Done, is_open(opened)))
        });
        let rows = Block::Repos(rows.collect());
        let told = Told {
            tone: ToldTone::NeedsYou,
            ..self.with_the_title(push::LINKS_ARE_MISSING.to_string())
        };
        let url = self
            .so_far
            .latest
            .pull_request_of(&self.repo.worktree)
            .map(|opened| opened.url.as_str())
            .filter(|url| self.failed.command.is_none() && self.failed.output.ends_with(url));
        if let Some(url) = url {
            let address = Block::Output {
                first: None,
                rest: visible(url),
            };
            return Told {
                blocks: vec![rows, address],
                notes: vec![push::cant_read_the_url(&self.name)],
                buttons: vec![self.ask_an_agent()],
                ..told
            };
        }
        let output = Block::Output {
            first: None,
            rest: last_lines(&self.failed.output),
        };
        Told {
            blocks: vec![rows, output],
            notes: vec![push::couldnt_add_the_links(&self.name)],
            buttons: vec![Act::TryAgain, self.ask_an_agent()],
            ..told
        }
    }

    fn waits(&self) -> RepoState {
        RepoState::Said(push::waits_for(&self.name))
    }

    fn rows(&self, what_failed: RepoState) -> Vec<RepoRow> {
        let stopped_at_a_commit = self.failed.step == SendStep::Commit;
        self.so_far
            .included()
            .map(|repo| {
                let (mark, state) = if repo.worktree == self.repo.worktree {
                    (RepoMark::Failed, what_failed.clone())
                } else if self.so_far.is_pushed(repo) {
                    (RepoMark::Done, said(push::PUSHED))
                } else if stopped_at_a_commit && self.so_far.is_committed(repo) {
                    (RepoMark::Done, said(push::COMMITTED))
                } else {
                    (RepoMark::Waits, self.waits())
                };
                repo_row(repo, mark, state)
            })
            .collect()
    }
}

fn said(text: &str) -> RepoState {
    RepoState::Said(text.to_string())
}

fn repo_row(repo: &DraftRepo, mark: RepoMark, state: RepoState) -> RepoRow {
    RepoRow {
        repo: repo.repo.clone(),
        mark,
        state,
    }
}

fn last_line(output: &str) -> String {
    let mut lines = output.lines().rev().map(str::trim);
    let last = lines.find(|line| !line.is_empty());
    visible(last.unwrap_or_default())
}

fn last_lines(output: &str) -> String {
    let lines: Vec<&str> = output.trim().lines().collect();
    let first = lines.len().saturating_sub(LAST_LINES);
    visible_lines(&lines[first..].join("\n"))
}
