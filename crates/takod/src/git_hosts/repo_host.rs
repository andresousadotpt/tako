use std::path::Path;
use std::process::Command;
use std::time::Duration;

use gix_url::Scheme;
use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::{RemoteOnNoHost, RemotePlace};

use super::HostRepo;
use crate::git::process::run_within;
use crate::git::{Git, GitError, ignore_inherited_repo};
use crate::repo_id::{UPSTREAM, pick_remote};

pub const SSH: &str = "/usr/bin/ssh";
const SSH_LIMIT: Duration = Duration::from_secs(10);
const LFS_PATH: &str = "/info/lfs";
const GITHUB: &str = "github.com";
const GITLAB: &str = "gitlab.com";
const SSH_OVER_HTTPS: [(&str, &str); 2] =
    [("ssh.github.com", GITHUB), ("altssh.gitlab.com", GITLAB)];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remotes {
    pub names: Vec<String>,
    pub base: Option<String>,
    pub repo: Option<HostRepo>,
    pub on_no_host: Option<RemoteOnNoHost>,
}

impl Remotes {
    pub fn host_type(&self, type_you_set: Option<HostType>) -> Option<HostType> {
        let repo = self.repo.as_ref()?;
        known_type(&repo.host).or(type_you_set)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushTarget {
    pub remote: String,
    pub repo: HostRepo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushTo {
    One(PushTarget),
    SeveralUrls,
    NoHost,
}

impl PushTo {
    pub fn target(&self) -> Option<&PushTarget> {
        match self {
            PushTo::One(target) => Some(target),
            PushTo::SeveralUrls | PushTo::NoHost => None,
        }
    }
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
    let url = match &base {
        Some(remote) if names.contains(remote) => git
            .read_lines(folder, &["remote", "get-url", "--", remote])?
            .and_then(|urls| urls.into_iter().next()),
        _ => None,
    };
    let repo = url.as_deref().and_then(|url| from_url(url, ssh));
    let on_no_host = base
        .clone()
        .zip(url)
        .filter(|_| repo.is_none())
        .map(|(name, url)| RemoteOnNoHost {
            name,
            goes_to: place_on_no_host(&url),
        });
    Ok(Remotes {
        names,
        base,
        repo,
        on_no_host,
    })
}

fn place_on_no_host(url: &str) -> RemotePlace {
    let Ok(parsed) = gix_url::parse(url) else {
        return RemotePlace::Unknown;
    };
    match parsed.scheme {
        Scheme::File => RemotePlace::Folder {
            path: String::from_utf8_lossy(&parsed.path).into_owned().into(),
        },
        Scheme::Ssh | Scheme::Https | Scheme::Http | Scheme::Git => without_login(url)
            .map_or(RemotePlace::Unknown, |address| RemotePlace::Address {
                address,
            }),
        Scheme::Ext | Scheme::Helper(_) | Scheme::HelperUrl(_) => RemotePlace::Unknown,
    }
}

pub fn remote_of(
    git: &Git,
    ssh: &Path,
    folder: &Path,
    repo: &HostRepo,
) -> Result<Option<String>, GitError> {
    let names = names(git, folder)?;
    for name in names.into_iter().filter(|name| !name.starts_with('-')) {
        let urls = git.read_lines(folder, &["remote", "get-url", "--", &name])?;
        let url = urls.and_then(|urls| urls.into_iter().next());
        let is_it = url
            .and_then(|url| from_url(&url, ssh))
            .is_some_and(|found| found.is_same(repo));
        if is_it {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

#[derive(Debug, Default)]
pub struct PushUrls {
    remote: String,
    urls: Vec<String>,
}

impl PushUrls {
    pub fn read(git: &Git, folder: &Path, names: &[String]) -> Result<PushUrls, GitError> {
        let Some(remote) = pick_remote(names).filter(|name| !name.starts_with('-')) else {
            return Ok(PushUrls::default());
        };
        let urls = git.read_lines(folder, &["remote", "get-url", "--push", "--all", remote])?;
        Ok(PushUrls {
            remote: remote.to_string(),
            urls: urls.unwrap_or_default(),
        })
    }

    pub fn push_to(&self, ssh: &Path) -> PushTo {
        match self.urls.as_slice() {
            [url] => from_url(url, ssh).map_or(PushTo::NoHost, |repo| {
                PushTo::One(PushTarget {
                    remote: self.remote.clone(),
                    repo,
                })
            }),
            [] => PushTo::NoHost,
            _ => PushTo::SeveralUrls,
        }
    }

    pub fn on_no_host(&self, ssh: &Path) -> Option<RemoteOnNoHost> {
        let [url] = self.urls.as_slice() else {
            return None;
        };
        from_url(url, ssh).is_none().then(|| RemoteOnNoHost {
            name: self.remote.clone(),
            goes_to: place_on_no_host(url),
        })
    }

    pub fn places(&self, ssh: &Path) -> Vec<String> {
        self.urls.iter().filter_map(|url| place(url, ssh)).collect()
    }
}

fn place(url: &str, ssh: &Path) -> Option<String> {
    match from_url(url, ssh) {
        Some(repo) => Some(repo.to_string()),
        None => without_login(url),
    }
}

pub fn is_over_ssh(url: &str) -> bool {
    gix_url::parse(url).is_ok_and(|url| url.scheme == Scheme::Ssh)
}

pub fn lfs_place(url: &str, ssh: &Path) -> Option<String> {
    let is_plain = |letter: char| !letter.is_whitespace() && !letter.is_control() && letter != '\\';
    let url = url.trim_end_matches('/');
    let url = url.strip_suffix(LFS_PATH).unwrap_or(url);
    let is_known = match gix_url::parse(url).ok()?.scheme {
        Scheme::Ssh | Scheme::Https | Scheme::Http | Scheme::Git => true,
        Scheme::File => url.starts_with('/') || url.starts_with("file://"),
        Scheme::Ext | Scheme::Helper(_) | Scheme::HelperUrl(_) => false,
    };
    (is_known && url.chars().all(is_plain))
        .then(|| place(url, ssh))
        .flatten()
}

fn without_login(url: &str) -> Option<String> {
    let mut url = gix_url::parse(url).ok()?;
    url.set_user(None);
    url.set_password(None);
    url.path = url.path_query_fragment().path.to_owned();
    Some(url.to_bstring().to_string())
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
    use crate::git::test_repo::{self, TestRepo};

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
    fn a_remote_on_no_host_says_where_it_goes_without_its_login() {
        let folder = |path: &str| RemotePlace::Folder { path: path.into() };
        let address = |address: &str| RemotePlace::Address {
            address: address.to_string(),
        };
        let examples = [
            ("/srv/git/web.git", folder("/srv/git/web.git")),
            ("file:///srv/git/web.git", folder("/srv/git/web.git")),
            (
                "git://git.example.com/acme/web.git",
                address("git://git.example.com/acme/web.git"),
            ),
            (
                "https://sam:not-a-password@github.com/acme/..",
                address("https://github.com/acme/.."),
            ),
            ("ext::sh -c connect", RemotePlace::Unknown),
        ];
        for (url, expected) in examples {
            assert_eq!(place_on_no_host(url), expected, "{url}");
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

    fn pushes_to(repo: &TestRepo) -> Option<String> {
        let git = test_repo::git_of(Path::new("/usr/bin/git"));
        let names = names(&git, repo.path()).unwrap();
        let urls = PushUrls::read(&git, repo.path(), &names).unwrap();
        let push_to = urls.push_to(Path::new(NO_SSH));
        let target = push_to.target()?;
        Some(format!("{} {}", target.remote, target.repo))
    }

    #[test]
    fn pushes_go_to_your_fork_and_not_to_upstream() {
        let repo = repo_with(&[
            ("origin", "git@github.com:sam/api.git"),
            ("upstream", "git@github.com:acme/api.git"),
        ]);
        let expected = Some("origin github.com/sam/api".to_string());
        assert_eq!(pushes_to(&repo), expected);
    }

    #[test]
    fn a_push_url_names_the_repo_that_gets_the_branch() {
        let repo = repo_with(&[("origin", "https://github.com/acme/api")]);
        let set = |url: &str| repo.git(&["remote", "set-url", "--push", "origin", url]);
        set("git@github.com:sam/api.git");
        let fork = Some("origin github.com/sam/api".to_string());
        assert_eq!(pushes_to(&repo), fork);
        for on_no_host in ["/srv/git/api.git", "git://git.example.com/acme/api.git"] {
            set(on_no_host);
            assert_eq!(pushes_to(&repo), None, "{on_no_host}");
        }
    }

    #[test]
    fn a_remote_that_pushes_to_several_urls_has_no_target() {
        let first = "https://github.com/acme/api";
        let second = "https://git.example.com/acme/api";
        for option in [
            ["--add", "origin"].as_slice(),
            &["--add", "--push", "origin"],
        ] {
            let repo = repo_with(&[("origin", first)]);
            if option.contains(&"--push") {
                repo.git(&["remote", "set-url", "--push", "origin", first]);
            }
            repo.git(&[&["remote", "set-url"], option, &[second]].concat());
            let git = test_repo::git_of(Path::new("/usr/bin/git"));
            let names = names(&git, repo.path()).unwrap();
            let urls = PushUrls::read(&git, repo.path(), &names).unwrap();
            assert_eq!(urls.push_to(Path::new(NO_SSH)), PushTo::SeveralUrls);
            assert_eq!(
                urls.places(Path::new(NO_SSH)),
                ["github.com/acme/api", "git.example.com/acme/api"]
            );
        }
    }

    #[test]
    fn a_place_never_has_a_user_name_or_a_password() {
        let urls = PushUrls {
            remote: "origin".to_string(),
            urls: [
                "https://sam:not-a-password@github.com/acme/api.git",
                "git://sam:not-a-password@git.example.com/acme/api.git",
                "/srv/git/api.git",
            ]
            .map(str::to_string)
            .to_vec(),
        };
        let expected = [
            "github.com/acme/api",
            "git://git.example.com/acme/api.git",
            "/srv/git/api.git",
        ];
        assert_eq!(urls.places(Path::new(NO_SSH)), expected);
    }

    #[test]
    fn an_lfs_server_has_the_same_name_as_the_repo_it_belongs_to() {
        let examples = [
            ("git@github.com:acme/api.git", Some("github.com/acme/api")),
            (
                "https://sam:not-a-password@github.com/acme/api.git/info/lfs",
                Some("github.com/acme/api"),
            ),
            (
                "https://sam:not-a-password@lfs.example.com/?token=not-a-token",
                Some("https://lfs.example.com/"),
            ),
            ("/srv/lfs", Some("/srv/lfs")),
            ("lfs", None),
            ("other::https://lfs.example.com/acme/api", None),
            ("https://lfs.example.com\\@git.example.com/acme/api", None),
            ("https://lfs.example.com/acme/a pi", None),
        ];
        for (url, expected) in examples {
            assert_eq!(lfs_place(url, Path::new(NO_SSH)).as_deref(), expected);
        }
    }

    #[test]
    fn a_repo_with_no_remote_pushes_nowhere() {
        assert_eq!(pushes_to(&TestRepo::new()), None);
    }

    fn base(repo: &TestRepo, you_set: Option<&str>) -> (Option<String>, Option<String>) {
        let git = test_repo::git_of(Path::new("/usr/bin/git"));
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
