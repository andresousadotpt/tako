use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::git_host::{HostNotReadyData, HostType, NotReadyReason};
use tako_protocol::storage::RepoId;

use crate::agents::env::AgentEnv;
use crate::daemon::Daemon;
use crate::git::{Git, GitError, remote_head};
use crate::git_hosts::repo_host::{self, Remotes, SSH};
use crate::git_hosts::{self, CliSetup, GitHost, HostRepo, SignIn};
use crate::repo_id;
use crate::repo_settings::{self, GitSettings};
use crate::worktree_methods::{git_failed, git_failed_in};

const GITHUB_PATH_PARTS: usize = 2;

pub type Driver = Box<dyn GitHost + Send + Sync>;

pub struct RepoFolder {
    pub daemon: Arc<Daemon>,
    pub git: Git,
    pub folder: PathBuf,
    env: AgentEnv,
    known_repo: Option<RepoId>,
}

pub struct ReadyHost {
    pub repo: HostRepo,
    pub host_type: HostType,
    pub base_remote: String,
    pub remotes: Vec<String>,
    pub cli: &'static str,
    pub account: Option<String>,
    pub token_in_plain_text: bool,
    pub driver: Box<dyn GitHost + Send + Sync>,
}

impl RepoFolder {
    pub async fn open(daemon: Arc<Daemon>, folder: PathBuf) -> RepoFolder {
        RepoFolder {
            git: daemon.git().await,
            env: daemon.agents().env().await,
            daemon,
            folder,
            known_repo: None,
        }
    }

    pub async fn of_worktree(daemon: Arc<Daemon>, repo: RepoId, worktree: PathBuf) -> RepoFolder {
        RepoFolder {
            known_repo: Some(repo),
            ..RepoFolder::open(daemon, worktree).await
        }
    }

    pub fn repo_id(&self) -> Result<Option<RepoId>, RpcError> {
        if self.known_repo.is_some() {
            return Ok(self.known_repo.clone());
        }
        let config = self.daemon.config();
        repo_id::identify(&config.git, &config.home, &self.folder)
            .map_err(|error| self.git_failed(error))
    }

    pub fn git_failed(&self, error: GitError) -> RpcError {
        match &self.known_repo {
            Some(repo) => git_failed_in(&self.daemon, repo, &error),
            None => git_failed(&self.daemon, error),
        }
    }

    pub fn git_settings(&self) -> Result<GitSettings, RpcError> {
        match self.repo_id()? {
            Some(repo) => repo_settings::read_git(&self.daemon.config().home, &repo)
                .map_err(RpcError::settings_broken),
            None => Ok(GitSettings::default()),
        }
    }

    pub fn remotes(&self, settings: &GitSettings) -> Result<Remotes, RpcError> {
        let base_you_set = settings.base_remote.as_deref();
        repo_host::read(&self.git, Path::new(SSH), &self.folder, base_you_set)
            .map_err(|error| self.git_failed(error))
    }

    pub fn ready_host(&self) -> Result<ReadyHost, RpcError> {
        let settings = self.git_settings()?;
        let remotes = self.remotes(&settings)?;
        self.sign_in(remotes, settings.host)
            .map_err(|problem| RpcError::host_not_ready(*problem))
    }

    pub fn host_to_read(&self) -> Result<(HostRepo, Driver), RpcError> {
        let settings = self.git_settings()?;
        let remotes = self.remotes(&settings)?;
        let host_type = remotes.host_type(settings.host);
        let driver = host_type.and_then(|host_type| self.driver(host_type));
        if let (Some(repo), Some(driver)) = (&remotes.repo, driver) {
            return Ok((repo.clone(), driver));
        }
        let ready = self
            .sign_in(remotes, settings.host)
            .map_err(|problem| RpcError::host_not_ready(*problem))?;
        Ok((ready.repo, ready.driver))
    }

    pub fn fetch_head(&self, number: u64, commit: &str) -> Result<(), RpcError> {
        let settings = self.git_settings()?;
        let remotes = self.remotes(&settings)?;
        let reference = match remotes.host_type(settings.host) {
            Some(HostType::Gitlab) => format!("refs/merge-requests/{number}/head"),
            _ => format!("refs/pull/{number}/head"),
        };
        let remote = remotes.base.unwrap_or_default();
        remote_head::fetch_commit(&self.git, &self.folder, (&remote, &reference), commit)
            .map_err(|error| self.git_failed(error))
    }

    pub fn sign_in(
        &self,
        remotes: Remotes,
        type_you_set: Option<HostType>,
    ) -> Result<ReadyHost, Box<HostNotReadyData>> {
        let mut problem = Box::new(HostNotReadyData {
            reason: NotReadyReason::NoRemote,
            repo: self.known_repo.clone(),
            host: None,
            host_type: None,
            base_remote: remotes.base.clone(),
            remotes: remotes.names.clone(),
            output: None,
        });
        let (Some(repo), Some(base_remote)) = (remotes.repo, remotes.base) else {
            return Err(problem);
        };
        problem.host = Some(repo.host.clone());
        let Some(host_type) = repo_host::known_type(&repo.host).or(type_you_set) else {
            problem.reason = NotReadyReason::UnknownHost;
            return Err(problem);
        };
        problem.host_type = Some(host_type);
        if host_type == HostType::Github && repo.path.split('/').count() != GITHUB_PATH_PARTS {
            return Err(problem);
        }
        let Some(cli) = host_type.cli() else {
            problem.reason = NotReadyReason::OtherHost;
            return Err(problem);
        };
        let Some(driver) = self.driver(host_type) else {
            problem.reason = NotReadyReason::CliMissing;
            return Err(problem);
        };
        match driver.sign_in(&repo.host) {
            Ok(SignIn::SignedIn {
                account,
                plain_text_token,
            }) => Ok(ReadyHost {
                repo,
                host_type,
                base_remote,
                remotes: remotes.names,
                cli,
                account,
                token_in_plain_text: plain_text_token,
                driver,
            }),
            Ok(SignIn::SignedOut) => {
                problem.reason = NotReadyReason::SignedOut;
                Err(problem)
            }
            Err(error) => {
                problem.reason = NotReadyReason::CliFailed;
                problem.output = Some(error.to_string());
                Err(problem)
            }
        }
    }

    pub fn driver(&self, host_type: HostType) -> Option<Box<dyn GitHost + Send + Sync>> {
        let config = self.daemon.config();
        let program = match host_type {
            HostType::Github => &config.gh,
            HostType::Gitlab => &config.glab,
            HostType::Other => return None,
        };
        let program = self.env.find(program)?;
        git_hosts::driver(host_type, self.cli_setup(program))
    }

    fn cli_setup(&self, program: PathBuf) -> CliSetup {
        CliSetup::new(program)
            .with_search_path(self.env.path.clone())
            .with_known_values(self.daemon.secret_values())
    }
}
