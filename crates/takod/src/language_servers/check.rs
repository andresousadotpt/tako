use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use notify_debouncer_full::notify;
use tako_protocol::language_server::Language;
use tokio::sync::mpsc::UnboundedSender;

use super::choices::{self, Facts, FolderKind, Verdict};
use super::installed;
use super::place::Place;
use super::program_files::accepted::Accepted;
use super::watch::{Change, FolderWatch};
use crate::agents::env::AgentEnv;
use crate::agents::start::StartPlan;
use crate::daemon::Daemon;
use crate::git::Git;
use crate::trust_methods;
use crate::worktrees::WORKTREES;

pub type Watching = Option<Arc<FolderWatch>>;

pub struct Checked {
    pub watching: Watching,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Verdict(Verdict),
    MayStart { repo_code: bool, plan: StartPlan },
    NotInstalled,
    Failed(String),
}

pub struct Check {
    pub daemon: Arc<Daemon>,
    pub place: Place,
    pub language: Language,
    pub watching: Watching,
    pub changed: UnboundedSender<Change>,
    pub finds_the_program: bool,
}

impl Check {
    pub async fn run(mut self) -> Checked {
        if self.place.repo.is_none() {
            self.place.repo = trust_methods::repo_of(&self.daemon, &self.place.folder).await;
        }
        let trusted_as = (self.place.trusted_as.clone(), self.place.repo.clone());
        trust_methods::check_unchecked(&self.daemon, &vec![trusted_as]).await;
        let your_path = self.daemon.agents().env().await;
        tokio::task::spawn_blocking(move || self.look(&your_path))
            .await
            .unwrap_or_else(|error| Checked {
                watching: None,
                outcome: Outcome::Failed(error.to_string()),
            })
    }

    fn look(mut self, your_path: &AgentEnv) -> Checked {
        let outcome = self
            .outcome(your_path)
            .unwrap_or_else(|error| Outcome::Failed(error.to_string()));
        Checked {
            watching: self.watching,
            outcome,
        }
    }

    fn outcome(&mut self, your_path: &AgentEnv) -> notify::Result<Outcome> {
        let verdict = self.verdict()?;
        let Verdict::MayRun { repo_code } = verdict else {
            return Ok(Outcome::Verdict(verdict));
        };
        if !self.finds_the_program {
            return Ok(Outcome::Verdict(verdict));
        }
        let mut never_from = self.place.session_folders.clone();
        never_from.push(self.daemon.config().home.join(WORKTREES));
        let plan = installed::find(
            self.language,
            your_path,
            &never_from,
            &self.place.real_folder,
            self.daemon.config().language_servers.version,
        );
        Ok(
            plan.map_or(Outcome::NotInstalled, |plan| Outcome::MayStart {
                repo_code,
                plan,
            }),
        )
    }

    fn verdict(&mut self) -> notify::Result<Verdict> {
        let mut facts = self.facts();
        let verdict = choices::verdict(&facts);
        let Some(repo) = &self.place.repo else {
            return Ok(verdict);
        };
        if !matches!(verdict, Verdict::MayRun { .. }) {
            return Ok(verdict);
        }
        let accepted = Accepted::of(&self.daemon.config().home, repo);
        let watching = match &self.watching {
            Some(watching) => Arc::clone(watching),
            None => self.watch()?,
        };
        self.watching = Some(Arc::clone(&watching));
        if self.language == Language::Rust {
            let found = watching.scan()?;
            facts.has_rust_analyzer_toml = found.has_rust_analyzer_toml();
            facts.not_accepted = accepted.first_not_accepted(&found);
        }
        Ok(choices::verdict(&facts))
    }

    fn watch(&self) -> notify::Result<Arc<FolderWatch>> {
        let git = Git::new(&self.daemon.config().git);
        FolderWatch::start(
            self.language,
            &top_folder(&git, &self.place)?,
            &self.place.real_folder,
            self.changed.clone(),
        )
        .map(Arc::new)
    }

    fn facts(&self) -> Facts {
        let choice = self.place.repo.as_ref().and_then(|repo| {
            choices::read(&self.daemon.config().home, repo, self.language)
                .inspect_err(|error| tracing::warn!(?error, "can't read a repo's settings"))
                .ok()
                .flatten()
        });
        Facts {
            has_repo: self.place.repo.is_some(),
            is_trusted: self.daemon.trust().is_trusted(&self.place.trusted_as),
            choice,
            folder: self.place.kind,
            has_rust_analyzer_toml: false,
            not_accepted: None,
        }
    }
}

pub fn top_folder(git: &Git, place: &Place) -> io::Result<PathBuf> {
    if place.kind == FolderKind::ArmsWorktree {
        return Ok(place.real_folder.clone());
    }
    let top = git
        .read_line(&place.real_folder, &["rev-parse", "--show-toplevel"])
        .map_err(|error| io::Error::other(error.to_string()))?;
    fs::canonicalize(top)
}
