use std::path::Path;
use std::process::Command;
use std::time::Duration;

use gix_url::Scheme;
use tako_protocol::git_host::HostType;

use super::HostRepo;
use crate::git::process::run_within;
use crate::git::{Git, GitError, ignore_inherited_repo};
use crate::repo_id::{UPSTREAM, pick_remote};

pub const SSH: &str = "/usr/bin/ssh";
const SSH_LIMIT: Duration = Duration::from_secs(10);
const GITHUB: &str = "github.com";
const GITLAB: &str = "gitlab.com";
const SSH_OVER_HTTPS: [(&str, &str); 2] =
    [("ssh.github.com", GITHUB), ("altssh.gitlab.com", GITLAB)];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remotes {
    pub names: Vec<String>,
    pub base: Option<String>,
    pub repo: Option<HostRepo>,
}

pub fn read(
    git: &Git,
    ssh: &Path,
    folder: &Path,
    base_you_set: Option<&str>,
) -> Result<Remotes, GitError> {
    let names = names(git, folder)?;
    let base = base_you_set
        .or_else(|| pick_base(&names))
        .map(str::to_string);
    let repo = match &base {
        Some(remote) if names.contains(remote) => git
            .read_lines(folder, &["remote", "get-url", "--", remote])?
            .and_then(|urls| urls.into_iter().next())
            .and_then(|url| from_url(&url, ssh)),
        _ => None,
    };
    Ok(Remotes { names, base, repo })
}

pub fn names(git: &Git, folder: &Path) -> Result<Vec<String>, GitError> {
    Ok(git.read_lines(folder, &["remote"])?.unwrap_or_default())
}

fn pick_base(names: &[String]) -> Option<&str> {
    names
        .iter()
        .map(String::as_str)
        .find(|name| *name == UPSTREAM)
        .or_else(|| pick_remote(names))
}

pub fn known_type(host: &str) -> Option<HostType> {
    match host {
        GITHUB => Some(HostType::Github),
        GITLAB => Some(HostType::Gitlab),
        _ => None,
    }
}

fn from_url(url: &str, ssh: &Path) -> Option<HostRepo> {
    let parsed = gix_url::parse(url).ok()?;
    let name = parsed.host_argument_safe()?.to_lowercase();
    let host = match (&parsed.scheme, parsed.port) {
        (Scheme::Ssh, _) => real_ssh_host(ssh, &name),
        (Scheme::Https | Scheme::Http, Some(port)) => format!("{name}:{port}"),
        (Scheme::Https | Scheme::Http, None) => name,
        _ => return None,
    };
    let path = String::from_utf8_lossy(parsed.path_query_fragment().path).into_owned();
    let path = path.trim_matches('/');
    HostRepo::new(&host, path.strip_suffix(".git").unwrap_or(path))
}

fn real_ssh_host(ssh: &Path, name: &str) -> String {
    let real = if known_type(name).is_some() {
        name.to_string()
    } else {
        ask_ssh(ssh, name).unwrap_or_else(|| name.to_string())
    };
    SSH_OVER_HTTPS
        .iter()
        .find(|(over_https, _)| *over_https == real)
        .map_or(real, |(_, host)| host.to_string())
}

fn ask_ssh(ssh: &Path, name: &str) -> Option<String> {
    let mut command = Command::new(ssh);
    ignore_inherited_repo(&mut command);
    command.args(["-G", "--", name]);
    let finished = run_within(&mut command, None, SSH_LIMIT)
        .inspect_err(|error| tracing::warn!(?error, "can't read a host's real name from ssh"))
        .ok()?;
    if !finished.status.success() {
        return None;
    }
    String::from_utf8_lossy(&finished.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("hostname "))
        .map(|host| host.trim().to_lowercase())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use super::*;
    use crate::git::test_repo::TestRepo;

    const NO_SSH: &str = "/no/such/ssh";

    fn fake_ssh(folder: &Path) -> PathBuf {
        let path = folder.join("ssh");
        let script = "#!/bin/sh\ncase \"$3\" in\nwork) echo 'user git'; echo 'hostname GitHub.com';;\nover-https) echo 'hostname ssh.github.com';;\n*) exit 255;;\nesac\n";
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn found(url: &str, ssh: &Path) -> Option<String> {
        from_url(url, ssh).map(|repo| repo.to_string())
    }

    #[test]
    fn reads_the_host_and_the_path_from_each_kind_of_url() {
        let examples = [
            ("git@github.com:acme/api.git", "github.com/acme/api"),
            ("https://github.com/Acme/API", "github.com/Acme/API"),
            (
                "ssh://git@gitlab.com:22/acme/apps/web.git/",
                "gitlab.com/acme/apps/web",
            ),
            (
                "https://git.example.com:8443/acme/api.git",
                "git.example.com:8443/acme/api",
            ),
        ];
        for (url, expected) in examples {
            assert_eq!(found(url, Path::new(NO_SSH)).as_deref(), Some(expected));
        }
    }

    #[test]
    fn a_local_or_unsafe_url_is_on_no_host() {
        for url in [
            "/srv/git/acme/api.git",
            "file:///srv/git/acme/api.git",
            "git://git.example.com/acme/api.git",
            "ssh://-oProxyCommand=x/acme/api.git",
            "https://github.com/acme/..",
        ] {
            assert_eq!(found(url, Path::new(NO_SSH)), None, "{url}");
        }
    }

    #[test]
    fn an_ssh_alias_gives_the_real_host() {
        let folder = tempfile::tempdir().unwrap();
        let ssh = fake_ssh(folder.path());
        let expected = Some("github.com/acme/api".to_string());
        assert_eq!(found("git@work:acme/api.git", &ssh), expected);
        assert_eq!(found("git@over-https:acme/api.git", &ssh), expected);
        assert_eq!(
            found("git@git.example.com:acme/api.git", &ssh).as_deref(),
            Some("git.example.com/acme/api")
        );
    }

    fn repo_with(remotes: &[(&str, &str)]) -> TestRepo {
        let repo = TestRepo::new();
        for (name, url) in remotes {
            repo.git(&["remote", "add", name, url]);
        }
        repo
    }

    fn base(repo: &TestRepo, you_set: Option<&str>) -> (Option<String>, Option<String>) {
        let git = Git::new(Path::new("/usr/bin/git"));
        let remotes = read(&git, Path::new(NO_SSH), repo.path(), you_set).unwrap();
        (remotes.base, remotes.repo.map(|repo| repo.to_string()))
    }

    fn some(remote: &str, repo: &str) -> (Option<String>, Option<String>) {
        (Some(remote.to_string()), Some(repo.to_string()))
    }

    #[test]
    fn the_base_is_the_one_you_set_then_upstream_then_origin() {
        let origin = ("origin", "https://github.com/sam/api.git");
        let upstream = ("upstream", "https://github.com/acme/api.git");
        let fork = repo_with(&[origin, upstream]);
        assert_eq!(base(&fork, None), some("upstream", "github.com/acme/api"));
        assert_eq!(
            base(&fork, Some("origin")),
            some("origin", "github.com/sam/api")
        );
        assert_eq!(
            base(&repo_with(&[origin]), None),
            some("origin", "github.com/sam/api")
        );
    }

    #[test]
    fn a_remote_that_is_gone_isnt_swapped_for_another() {
        let repo = repo_with(&[("origin", "https://github.com/acme/api.git")]);
        assert_eq!(
            base(&repo, Some("mirror")),
            (Some("mirror".to_string()), None)
        );
        assert_eq!(base(&repo_with(&[]), None), (None, None));
    }
}
