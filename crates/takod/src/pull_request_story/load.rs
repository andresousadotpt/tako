use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::PullRequestReading;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::daemon::Daemon;
use crate::git::pull_request::{Commits, KeptPullRequest, Source, is_commit_id};
use crate::git::{Git, GitError};
use crate::git_hosts::repo_host::{self, Remotes, SSH};
use crate::git_hosts::{HostError, HostRepo, Polled, PullRequest, PullRequestId};
use crate::repo_folder::RepoFolder;
use crate::session_methods::identify_folders;
use crate::sessions::pull_request::Place;
use crate::trust_methods;

const NO_BASE_YET: &str = "The host hasn't compared this pull request with its base branch yet.";

pub struct Loaded {
    pub link: PullRequestLink,
    pub folder: PathBuf,
    pub pull_request: PullRequest,
    pub commits: Commits,
}

pub struct Theirs {
    pub session: SessionId,
    pub id: PullRequestId,
    pub remote: String,
    pub repo_folder: RepoFolder,
}

pub async fn load(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    chosen: Option<PathBuf>,
) -> Result<Loaded, PullRequestReading> {
    let file = daemon.session_file(session).ok();
    let record = file.and_then(|file| file.pull_request);
    let record = record.ok_or(PullRequestReading::NotFound)?;
    let link = record.link;
    let id = PullRequestId::of(&link).ok_or(PullRequestReading::NotFound)?;
    let known_folder = record.place.map(|place| place.folder);
    let folders = match chosen.or(known_folder) {
        Some(folder) => vec![folder],
        None => folders_to_search(daemon, &link),
    };
    let found = find(daemon.git().await, folders, id.repo.clone()).await;
    let (folder, remote) = found.ok_or(PullRequestReading::NeedsAFolder)?;
    remember_the_folder(daemon, session, &folder).await?;
    let theirs = Theirs {
        session: session.clone(),
        id,
        remote,
        repo_folder: RepoFolder::open(Arc::clone(daemon), folder.clone()).await,
    };
    let host_type = link.host_type;
    let read = tokio::task::spawn_blocking(move || theirs.read_for_the_first_time(host_type))
        .await
        .unwrap_or_else(|error| Err(failed(error.to_string())));
    let (pull_request, commits) = read.map_err(|stopped| without_secrets(daemon, stopped))?;
    Ok(Loaded {
        link,
        folder,
        pull_request,
        commits,
    })
}

fn folders_to_search(daemon: &Daemon, link: &PullRequestLink) -> Vec<PathBuf> {
    let its_repo = RepoId(format!("{}/{}", link.host, link.project));
    let mut repos = daemon.list_repos().repos;
    repos.sort_by_key(|listed| listed.repo != its_repo);
    repos
        .into_iter()
        .filter(|listed| !listed.repo.is_a_folder())
        .flat_map(|listed| listed.folders)
        .collect()
}

async fn find(git: Git, folders: Vec<PathBuf>, repo: HostRepo) -> Option<(PathBuf, String)> {
    let search = move || {
        folders
            .into_iter()
            .filter(|folder| folder.is_dir())
            .find_map(|folder| Some((folder.clone(), remote_of(&git, &folder, &repo)?)))
    };
    tokio::task::spawn_blocking(search).await.ok().flatten()
}

fn remote_of(git: &Git, folder: &Path, repo: &HostRepo) -> Option<String> {
    repo_host::remote_of(git, Path::new(SSH), folder, repo)
        .ok()
        .flatten()
}

async fn remember_the_folder(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    folder: &Path,
) -> Result<(), PullRequestReading> {
    let identified = identify_folders(daemon, vec![folder.to_path_buf()]).await;
    let repo = identified.repos.first().and_then(|(_, repo)| repo.clone());
    let repo = repo
        .filter(|repo| !repo.is_a_folder())
        .ok_or(PullRequestReading::NeedsAFolder)?;
    trust_methods::check_folders(daemon, &identified.repos);
    let place = Place {
        folder: folder.to_path_buf(),
        repo,
    };
    daemon.change_session(session, |file| {
        if !file.folders.contains(&place.folder) {
            file.folders.insert(0, place.folder.clone());
        }
        file.add_repos(&identified.repos);
        if let Some(theirs) = &mut file.pull_request {
            theirs.place = Some(place);
        }
    });
    Ok(())
}

impl Theirs {
    fn read_for_the_first_time(
        &self,
        host_type: HostType,
    ) -> Result<(PullRequest, Commits), PullRequestReading> {
        let remotes = Remotes {
            names: vec![self.remote.clone()],
            base: Some(self.remote.clone()),
            repo: Some(self.id.repo.clone()),
            on_no_host: None,
        };
        let host = self
            .repo_folder
            .sign_in(remotes, Some(host_type))
            .map_err(|problem| PullRequestReading::NotReady { problem })?;
        let polled = host.driver.read(&self.id, None).map_err(host_failed)?;
        let Polled::Read { pull_request, .. } = polled else {
            return Err(PullRequestReading::NotFound);
        };
        let commits = self.fetch(host.host_type, &pull_request)?;
        self.kept().show(&commits.head).map_err(git_failed)?;
        Ok((*pull_request, commits))
    }

    pub fn fetch(
        &self,
        host_type: HostType,
        pull_request: &PullRequest,
    ) -> Result<Commits, PullRequestReading> {
        let base = pull_request.base_commit.as_deref();
        let source = Source {
            remote: &self.remote,
            reference: &head_reference(host_type, self.id.number),
            base: base
                .filter(|base| is_commit_id(base))
                .ok_or_else(|| failed(NO_BASE_YET.to_string()))?,
        };
        self.kept().fetch(&source).map_err(git_failed)
    }

    pub fn kept(&self) -> KeptPullRequest<'_> {
        KeptPullRequest {
            git: &self.repo_folder.git,
            folder: &self.repo_folder.folder,
            session: &self.session,
            number: self.id.number,
        }
    }
}

fn head_reference(host_type: HostType, number: u64) -> String {
    match host_type {
        HostType::Github | HostType::Other => format!("refs/pull/{number}/head"),
        HostType::Gitlab => format!("refs/merge-requests/{number}/head"),
    }
}

fn host_failed(error: HostError) -> PullRequestReading {
    if error.is_not_found() {
        PullRequestReading::NotFound
    } else {
        failed(error.to_string())
    }
}

fn git_failed(error: GitError) -> PullRequestReading {
    failed(error.to_string())
}

fn failed(output: String) -> PullRequestReading {
    PullRequestReading::Failed { output }
}

fn without_secrets(daemon: &Daemon, stopped: PullRequestReading) -> PullRequestReading {
    match stopped {
        PullRequestReading::Failed { output } => {
            failed(tako_redact::redact(&output, &daemon.secret_values()))
        }
        other => other,
    }
}
