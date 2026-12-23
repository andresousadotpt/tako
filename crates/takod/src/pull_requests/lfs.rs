use std::path::Path;

use tako_protocol::pull_request::LfsServer;

use crate::git::lfs_server::LfsSettings;
use crate::git::{Git, GitError, lfs, unpushed};
use crate::git_hosts::repo_host::{self, PushTarget, SSH};

pub struct Pushed<'a> {
    pub to: &'a PushTarget,
    pub commits: &'a [String],
    pub to_commit: &'a [String],
}

pub fn server(
    git: &Git,
    worktree: &Path,
    pushed: &Pushed,
    known_values: &[String],
) -> Result<LfsServer, GitError> {
    let Some(settings) = LfsSettings::read(git, worktree)? else {
        return Ok(LfsServer::None);
    };
    let server = match settings.push_url(&pushed.to.remote) {
        Some(url) => named_by(&url, pushed.to),
        None => LfsServer::Unknown,
    };
    if server == LfsServer::None || !has_files(git, worktree, pushed)? {
        return Ok(LfsServer::None);
    }
    Ok(match server {
        LfsServer::Other { place } => LfsServer::Other {
            place: tako_redact::redact(&place, known_values),
        },
        same => same,
    })
}

fn named_by(url: &str, push_to: &PushTarget) -> LfsServer {
    match repo_host::lfs_place(url, SSH.as_ref()) {
        Some(place) if place == push_to.repo.to_string() => LfsServer::None,
        Some(place) if !repo_host::is_over_ssh(url) => LfsServer::Other { place },
        _ => LfsServer::Unknown,
    }
}

fn has_files(git: &Git, worktree: &Path, pushed: &Pushed) -> Result<bool, GitError> {
    Ok(lfs::tracks_any_of(git, worktree, pushed.to_commit)?
        || unpushed::has_lfs_files(git, worktree, pushed.commits)?)
}

pub fn place(server: &LfsServer, push_to: &PushTarget) -> Option<String> {
    match server {
        LfsServer::None => Some(push_to.repo.to_string()),
        LfsServer::Other { place } => Some(place.clone()),
        LfsServer::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};
    use crate::git_hosts::HostRepo;

    const GIT_URL: &str = "git@github.com:acme/api.git";
    const LFS_URL: &str = "https://sam:not-a-password@lfs.example.com/acme/api";

    fn repo_with_lfs() -> TestRepo {
        let repo = TestRepo::with_a_commit();
        repo.git(&["remote", "add", "origin", GIT_URL]);
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo.git(&["config", "filter.lfs.clean", "cat"]);
        repo.write(".gitattributes", "*.psd filter=lfs\n");
        repo
    }

    fn server_for(repo: &TestRepo, to_commit: &[&str]) -> LfsServer {
        let git = test_repo::git();
        let to_commit: Vec<String> = to_commit.iter().map(|path| path.to_string()).collect();
        let pushed = Pushed {
            to: &PushTarget {
                remote: "origin".to_string(),
                repo: HostRepo::new("github.com", "acme/api").unwrap(),
            },
            commits: &unpushed::commits(&git, repo.path(), "HEAD").unwrap(),
            to_commit: &to_commit,
        };
        server(&git, repo.path(), &pushed, &[]).unwrap()
    }

    #[test]
    fn another_server_shows_only_when_a_file_goes_there() {
        let repo = repo_with_lfs();
        repo.git(&["config", "lfs.url", LFS_URL]);
        let other = LfsServer::Other {
            place: "lfs.example.com/acme/api".to_string(),
        };
        assert_eq!(server_for(&repo, &["a.txt"]), LfsServer::None);
        assert_eq!(server_for(&repo, &["a.psd"]), other);
        repo.write("a.psd", "pixels\n");
        repo.commit("Add");
        assert_eq!(server_for(&repo, &[]), other);
        repo.git(&["config", "--unset", "filter.lfs.clean"]);
        repo.git(&["config", "filter.lfs.process", ""]);
        assert_eq!(server_for(&repo, &["a.psd"]), LfsServer::None);
    }

    #[test]
    fn the_place_the_branch_goes_to_is_no_other_server() {
        let repo = repo_with_lfs();
        assert_eq!(server_for(&repo, &["a.psd"]), LfsServer::None);
        let same = "https://github.com/acme/api.git/info/lfs";
        repo.git(&["config", "lfs.url", same]);
        assert_eq!(server_for(&repo, &["a.psd"]), LfsServer::None);
    }

    #[test]
    fn a_server_tako_cant_tell_is_unknown_only_with_a_file_in_the_push() {
        let repo = repo_with_lfs();
        for url in ["somewhere", "git@lfs.example.com:acme/api.git"] {
            repo.git(&["config", "lfs.url", url]);
            assert_eq!(server_for(&repo, &["a.psd"]), LfsServer::Unknown, "{url}");
            assert_eq!(server_for(&repo, &["a.txt"]), LfsServer::None, "{url}");
        }
    }
}
