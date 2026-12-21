use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::git_host::{GitHostCheckResult, HostNotReadyData, HostType, NotReadyReason};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;

use crate::agents::env::AgentEnv;
use crate::daemon::Daemon;
use crate::git::Git;
use crate::git_hosts::repo_host::{self, Remotes, SSH};
use crate::git_hosts::{self, CliSetup, SignIn};
use crate::params::field;
use crate::repo_id;
use crate::repo_settings::{self, GitSettings};
use crate::storage::set_error;
use crate::worktree_methods::git_failed;

const GITHUB_PATH_PARTS: usize = 2;

struct RepoFolder {
    daemon: Arc<Daemon>,
    git: Git,
    env: AgentEnv,
    folder: PathBuf,
}

pub async fn check(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<GitHostCheckResult, RpcError> {
    let repo_folder = RepoFolder::open(daemon, params.as_ref()).await?;
    in_background(move || repo_folder.check()).await
}

pub async fn set(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let settings = GitSettings {
        host: field(params.as_ref(), "host_type")?,
        base_remote: field(params.as_ref(), "base_remote")?,
    };
    let repo_folder = RepoFolder::open(daemon, params.as_ref()).await?;
    in_background(move || repo_folder.set(&settings)).await
}

async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RpcError> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(RpcError::internal(error.to_string())))
}

impl RepoFolder {
    async fn open(daemon: Arc<Daemon>, params: Option<&Value>) -> Result<RepoFolder, RpcError> {
        let folder: PathBuf = field(params, "folder")?;
        if !folder.is_absolute() || !folder.is_dir() {
            return Err(RpcError::bad_folder(&folder));
        }
        Ok(RepoFolder {
            git: daemon.git().await,
            env: daemon.agents().env().await,
            daemon,
            folder,
        })
    }

    fn repo_id(&self) -> Result<Option<RepoId>, RpcError> {
        repo_id::identify(&self.daemon.config().git, &self.folder)
            .map_err(|error| git_failed(&self.daemon, error))
    }

    fn check(&self) -> Result<GitHostCheckResult, RpcError> {
        let settings = match self.repo_id()? {
            Some(repo) => repo_settings::read_git(&self.daemon.config().home, &repo)
                .map_err(RpcError::settings_broken)?,
            None => GitSettings::default(),
        };
        let base_you_set = settings.base_remote.as_deref();
        let remotes = repo_host::read(&self.git, Path::new(SSH), &self.folder, base_you_set)
            .map_err(|error| git_failed(&self.daemon, error))?;
        self.sign_in(remotes, settings.host)
            .map_err(RpcError::host_not_ready)
    }

    fn sign_in(
        &self,
        remotes: Remotes,
        type_you_set: Option<HostType>,
    ) -> Result<GitHostCheckResult, HostNotReadyData> {
        let mut problem = HostNotReadyData {
            reason: NotReadyReason::NoRemote,
            host: None,
            host_type: None,
            base_remote: remotes.base.clone(),
            remotes: remotes.names.clone(),
            output: None,
        };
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
            }) => Ok(GitHostCheckResult {
                host: repo.host,
                host_type,
                project: repo.path,
                base_remote,
                remotes: remotes.names,
                cli: cli.to_string(),
                account,
                token_in_plain_text: plain_text_token,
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

    fn set(&self, settings: &GitSettings) -> Result<Empty, RpcError> {
        if let Some(remote) = &settings.base_remote {
            let names = repo_host::names(&self.git, &self.folder)
                .map_err(|error| git_failed(&self.daemon, error))?;
            if !names.contains(remote) {
                return Err(RpcError::invalid_params("base_remote"));
            }
        }
        let repo = self
            .repo_id()?
            .ok_or_else(|| RpcError::not_found("repo", &self.folder.to_string_lossy()))?;
        repo_settings::write_git(&self.daemon.config().home, &repo, settings)
            .map_err(|error| set_error(vec!["git".to_string()], error))?;
        Ok(Empty {})
    }
}
