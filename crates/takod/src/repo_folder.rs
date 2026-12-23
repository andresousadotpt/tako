use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::git_host::{HostNotReadyData, HostType, NotReadyReason};
use tako_protocol::storage::RepoId;

use crate::agents::env::AgentEnv;
use crate::daemon::Daemon;
use crate::git::{Git, GitError};
use crate::git_hosts::repo_host::{self, Remotes, SSH};
use crate::git_hosts::{self, CliSetup, GitHost, HostRepo, SignIn};
use crate::repo_id;
use crate::repo_settings::{self, GitSettings};
use crate::worktree_methods::{git_failed, git_failed_in};

const GITHUB_PATH_PARTS: usize = 2;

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
        repo_id::identify(&self.daemon.config().git, &self.folder)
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

    fn sign_in(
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
        let Some((cli, program)) = self.cli(host_type) else {
            problem.reason = NotReadyReason::OtherHost;
            return Err(problem);
        };
        let driver = self
            .env
            .find(program)
            .and_then(|program| git_hosts::driver(host_type, self.cli_setup(program)));
        let Some(driver) = driver else {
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

    fn cli(&self, host_type: HostType) -> Option<(&'static str, &Path)> {
        let config = self.daemon.config();
        let program = match host_type {
            HostType::Github => &config.gh,
            HostType::Gitlab => &config.glab,
            HostType::Other => return None,
        };
        Some((host_type.cli()?, program))
    }

    fn cli_setup(&self, program: PathBuf) -> CliSetup {
        CliSetup::new(program)
            .with_search_path(self.env.path.clone())
            .with_known_values(self.daemon.secret_values())
    }
}
