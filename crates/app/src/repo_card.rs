mod view;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui::{Context, FocusHandle, Window};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::first_commit::{
    FirstCommit, FirstCommitParams, FirstCommitRow, RepoMakeParams, RepoMakeResult,
};
use tako_protocol::worktree::GitFailedData;
use tako_protocol::{CallError, code};

use crate::folder_undo::message;
use crate::labels;
use crate::labels::first_commit;
use crate::session_view::AskAnAgent;
use crate::sessions::folder_name;
use crate::story_view::StoryView;

#[derive(Default)]
pub struct RepoCard {
    stage: Stage,
    needs_focus: bool,
    number: u64,
}

#[derive(Default)]
enum Stage {
    #[default]
    Closed,
    Reads,
    Open(Box<Card>),
}

struct Card {
    folder: PathBuf,
    list: FirstCommit,
    left_out: BTreeSet<String>,
    has_changed: bool,
    may_have_a_repo: bool,
    step: Step,
    focus: FocusHandle,
}

enum Step {
    Asks,
    Makes,
    Failed(Failure),
}

struct Failure {
    command: Option<String>,
    output: String,
    at: Timestamp,
    ask_error: Option<String>,
}

impl Failure {
    fn of(error: &CallError) -> Failure {
        let git = match error {
            CallError::Rpc(error) if error.code == code::GIT_FAILED => {
                error.data_as::<GitFailedData>()
            }
            _ => None,
        };
        let (command, output) = match git {
            Some(git) => (git.command, git.output),
            None => (None, message(error)),
        };
        Failure {
            command,
            output,
            at: Timestamp::now(),
            ask_error: None,
        }
    }
}

impl Card {
    fn name(&self) -> String {
        folder_name(&self.folder)
    }

    fn is_checked(&self, row: &FirstCommitRow) -> bool {
        !self.left_out.contains(&row.path)
    }

    fn lists_again(&mut self, list: FirstCommit) {
        let is_as_before = |row: &FirstCommitRow| {
            let mut old_rows = self.list.rows.iter();
            old_rows.any(|old| old.path == row.path && old.why_not == row.why_not)
        };
        let unchecked = list.rows.iter().filter(|row| {
            if is_as_before(row) && row.is_up_to_you() {
                self.left_out.contains(&row.path)
            } else {
                row.why_not.is_some()
            }
        });
        self.left_out = unchecked.map(|row| row.path.clone()).collect();
        self.list = list;
        self.has_changed = true;
        self.step = Step::Asks;
    }
}

fn made_nothing(error: &CallError) -> bool {
    matches!(error, CallError::Rpc(error) if error.code == code::GIT_FAILED)
}

fn left_out_at_first(list: &FirstCommit) -> BTreeSet<String> {
    let unchecked = list.rows.iter().filter(|row| row.why_not.is_some());
    unchecked.map(|row| row.path.clone()).collect()
}

impl RepoCard {
    fn is_closed(&self) -> bool {
        matches!(self.stage, Stage::Closed)
    }

    fn card(&self) -> Option<&Card> {
        match &self.stage {
            Stage::Open(card) => Some(card),
            Stage::Closed | Stage::Reads => None,
        }
    }

    fn card_mut(&mut self) -> Option<&mut Card> {
        match &mut self.stage {
            Stage::Open(card) => Some(card),
            Stage::Closed | Stage::Reads => None,
        }
    }

    fn next_number(&mut self) -> u64 {
        self.number += 1;
        self.number
    }
}

impl StoryView {
    pub fn ask_to_make_a_repo(&mut self, folder: &Path, cx: &mut Context<StoryView>) {
        if self.repo_card().is_closed() {
            self.repo_card_mut().stage = Stage::Reads;
            self.close_undo_problem(cx);
            self.read_the_first_commit(folder, cx);
        }
    }

    fn read_the_first_commit(&mut self, folder: &Path, cx: &mut Context<StoryView>) {
        let Some(session) = self.session().cloned() else {
            return;
        };
        let folder = folder.to_path_buf();
        let params = FirstCommitParams {
            session,
            folder: folder.clone(),
        };
        let number = self.repo_card_mut().next_number();
        let reading = self
            .connection()
            .clone()
            .update(cx, |connection, cx| connection.first_commit(params, cx));
        cx.spawn(async move |view, cx| {
            let read = reading.await;
            view.update(cx, |view, cx| {
                if view.repo_card().number == number {
                    view.first_commit_read(folder, read, cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn first_commit_read(
        &mut self,
        folder: PathBuf,
        read: Result<FirstCommit, CallError>,
        cx: &mut Context<StoryView>,
    ) {
        match (read, self.repo_card_mut().card_mut()) {
            (Ok(list), Some(card)) => card.lists_again(list),
            (Err(error), Some(card)) => card.step = Step::Failed(Failure::of(&error)),
            (Ok(list), None) => {
                let card = Card {
                    left_out: left_out_at_first(&list),
                    list,
                    folder,
                    has_changed: false,
                    may_have_a_repo: false,
                    step: Step::Asks,
                    focus: cx.focus_handle(),
                };
                let repo_card = self.repo_card_mut();
                repo_card.stage = Stage::Open(Box::new(card));
                repo_card.needs_focus = true;
            }
            (Err(error), None) => {
                self.repo_card_mut().stage = Stage::Closed;
                if !matches!(error, CallError::Closed) {
                    let failure = Failure::of(&error);
                    self.folder_undo_mut().cant(folder, failure.output);
                }
            }
        }
    }

    fn check(&mut self, path: &str, cx: &mut Context<StoryView>) {
        let Some(card) = self.repo_card_mut().card_mut() else {
            return;
        };
        let can_change = matches!(card.step, Step::Asks)
            && card
                .list
                .rows
                .iter()
                .any(|row| row.path == path && row.is_up_to_you());
        if can_change && !card.left_out.remove(path) {
            card.left_out.insert(path.to_string());
        }
        cx.notify();
    }

    fn skip_git(&mut self, cx: &mut Context<StoryView>) {
        let makes = |card: &Card| matches!(card.step, Step::Makes);
        if !self.repo_card().card().is_some_and(makes) {
            self.forget_the_repo_card();
            cx.notify();
        }
    }

    pub fn make_a_repo(&mut self, cx: &mut Context<StoryView>) {
        let Some(session) = self.session().cloned() else {
            return;
        };
        let Some(card) = self.repo_card_mut().card_mut() else {
            return;
        };
        if matches!(card.step, Step::Makes) {
            return;
        }
        card.step = Step::Makes;
        let params = RepoMakeParams {
            session,
            folder: card.folder.clone(),
            leave_out: card.left_out.iter().cloned().collect(),
            revision: card.list.revision.clone(),
        };
        let number = self.repo_card_mut().next_number();
        let making = self
            .connection()
            .clone()
            .update(cx, |connection, cx| connection.make_a_repo(params, cx));
        cx.spawn(async move |view, cx| {
            let made = making.await;
            view.update(cx, |view, cx| {
                if view.repo_card().number == number {
                    view.repo_made(made, cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn repo_made(&mut self, made: Result<RepoMakeResult, CallError>, cx: &mut Context<StoryView>) {
        let error = match made {
            Ok(_) => return self.forget_the_repo_card(),
            Err(error) => error,
        };
        let has_changed = matches!(
            &error,
            CallError::Rpc(error) if error.code == code::FIRST_COMMIT_CHANGED
        );
        let Some(card) = self.repo_card_mut().card_mut() else {
            return;
        };
        if has_changed {
            let folder = card.folder.clone();
            self.read_the_first_commit(&folder, cx);
        } else {
            card.may_have_a_repo |= !made_nothing(&error);
            card.step = Step::Failed(Failure::of(&error));
        }
    }

    fn ask_about_the_repo(&mut self, cx: &mut Context<StoryView>) {
        let (Some(session), Some(card)) = (self.session(), self.repo_card().card()) else {
            return;
        };
        let Step::Failed(failure) = &card.step else {
            return;
        };
        let output = [failure.command.as_deref(), Some(failure.output.as_str())];
        let output: Vec<&str> = output.into_iter().flatten().collect();
        let ask = AskAnAgent {
            source: ErrorSource::Worktree {
                session: session.clone(),
                worktree: card.folder.clone(),
                path: None,
            },
            shown: ShownError {
                message: first_commit::failed_title(&card.name()),
                output: output.join("\n"),
                at: labels::in_your_time(&failure.at.to_string(), &TimeZone::system()),
            },
            folder: None,
        };
        cx.emit(ask);
    }

    pub fn show_repo_ask_error(&mut self, folder: &Path, error: &str) {
        let card = self.repo_card_mut().card_mut();
        let card = card.filter(|card| card.folder == folder);
        if let Some(Step::Failed(failure)) = card.map(|card| &mut card.step) {
            failure.ask_error = Some(error.to_string());
        }
    }

    pub fn forget_the_repo_card(&mut self) {
        let card = self.repo_card_mut();
        card.next_number();
        card.stage = Stage::Closed;
    }

    pub fn focus_the_repo_card(&mut self, window: &mut Window, cx: &mut Context<StoryView>) {
        let repo_card = self.repo_card_mut();
        if std::mem::take(&mut repo_card.needs_focus)
            && let Some(card) = repo_card.card()
        {
            card.focus.clone().focus(window, cx);
        }
    }
}
