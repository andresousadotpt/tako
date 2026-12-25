use std::sync::Arc;

use notify_debouncer_full::notify;
use tako_protocol::language_server::Language;
use tako_protocol::storage::RepoId;
use tokio::sync::mpsc::UnboundedSender;

use super::choices::{self, Facts, Verdict};
use super::installed;
use super::place::Place;
use super::program_files::LibrarySource;
use super::program_files::accepted::Accepted;
use super::reach::Reach;
use super::sandbox::{self, SandboxedPlan};
use super::watch::{Change, FolderWatch};
use crate::agents::env::AgentEnv;
use crate::agents::start::StartPlan;
use crate::daemon::Daemon;
use crate::trust_methods;

const NO_ANSWER_FROM_GIT: &str = "tako can't ask git about this folder.";

pub type Watching = Option<Arc<FolderWatch>>;

pub struct Checked {
    pub watching: Watching,
    pub outcome: Outcome,
}

pub enum Outcome {
    Verdict(Verdict),
    MayStart {
        repo_code: bool,
        plan: Box<SandboxedPlan>,
    },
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
    pub libraries: LibrarySource,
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
        let Some(repo) = self.place.repo.clone() else {
            return Ok(Outcome::Failed(NO_ANSWER_FROM_GIT.to_string()));
        };
        let facts = self.facts(&repo);
        let verdict = choices::verdict(&facts);
        if !matches!(verdict, Verdict::MayRun { .. }) {
            return Ok(Outcome::Verdict(verdict));
        }
        let reach = Reach::now(&self.daemon, &self.place, self.language)?;
        let verdict = self.verdict_on_the_files(&repo, facts, &reach)?;
        let Verdict::MayRun { repo_code } = verdict else {
            return Ok(Outcome::Verdict(verdict));
        };
        if !self.finds_the_program {
            return Ok(Outcome::Verdict(verdict));
        }
        let plan = installed::find(
            self.language,
            your_path,
            &reach.repo_folders(&self.daemon.config().home),
            &self.place.real_folder,
            self.daemon.config().language_servers.version,
        );
        let Some(plan) = plan else {
            return Ok(Outcome::NotInstalled);
        };
        Ok(match self.in_the_sandbox(&repo, &reach, plan, repo_code) {
            Ok(plan) => Outcome::MayStart {
                repo_code,
                plan: Box::new(plan),
            },
            Err(reason) => Outcome::Failed(reason),
        })
    }

    fn in_the_sandbox(
        &self,
        repo: &RepoId,
        reach: &Reach,
        plan: StartPlan,
        repo_code: bool,
    ) -> Result<SandboxedPlan, String> {
        let config = self.daemon.config();
        let servers = self.daemon.language_servers();
        let open_files = servers.open_files(&self.place.real_folder, self.language);
        let place = sandbox::Place {
            language: self.language,
            repo,
            reach,
            open_files: &open_files,
            repo_code,
            libraries: &self.libraries,
            fetch_limit: config.language_servers.fetch,
        };
        sandbox::wrap(&*config.sandbox, &config.home, &place, plan)
    }

    fn verdict_on_the_files(
        &mut self,
        repo: &RepoId,
        mut facts: Facts,
        reach: &Reach,
    ) -> notify::Result<Verdict> {
        let home = &self.daemon.config().home;
        let accepted = Accepted::of(home, &self.place.choice_is_kept_for(repo));
        let watching = match self
            .watching
            .take()
            .filter(|watching| watching.is_for(reach))
        {
            Some(watching) => watching,
            None => self.watch(reach)?,
        };
        self.watching = Some(Arc::clone(&watching));
        if self.language == Language::Rust {
            let found = watching.scan()?;
            facts.needs_repo_code = found.needs_repo_code(&reach.repo_folders(home));
            facts.not_accepted = accepted.first_not_accepted(&found);
            self.libraries = found.library_source(&self.place.real_folder);
        }
        Ok(choices::verdict(&facts))
    }

    fn watch(&self, reach: &Reach) -> notify::Result<Arc<FolderWatch>> {
        FolderWatch::start(self.language, reach.clone(), self.changed.clone()).map(Arc::new)
    }

    fn facts(&self, repo: &RepoId) -> Facts {
        let kept_for = self.place.choice_is_kept_for(repo);
        let choice = choices::read(&self.daemon.config().home, &kept_for, self.language)
            .inspect_err(|error| tracing::warn!(?error, "can't read a repo's settings"))
            .ok()
            .flatten();
        Facts {
            is_trusted: self.daemon.trust().is_trusted(&self.place.trusted_as),
            choice,
            folder: self.place.kind,
            needs_repo_code: None,
            not_accepted: None,
        }
    }
}
