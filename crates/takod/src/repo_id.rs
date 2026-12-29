use std::path::Path;

use gix_url::Scheme;
use tako_protocol::storage::{LOCAL_HOST, RepoId};

use crate::git::{Git, GitError};
use crate::scratch;

const ORIGIN: &str = "origin";
pub const UPSTREAM: &str = "upstream";

pub fn identify(git: &Path, home: &Path, folder: &Path) -> Result<Option<RepoId>, GitError> {
    if scratch::holds(home, folder) {
        return Ok(None);
    }
    let git = Git::new(git, home).with_no_network();
    let Some(remotes) = git.read_lines(folder, &["remote"])? else {
        return Ok(None);
    };
    if let Some(id) = remote_id(&git, folder, &remotes)? {
        return Ok(Some(id));
    }
    let roots = git.read_lines(folder, &["rev-list", "--max-parents=0", "HEAD"])?;
    Ok(roots
        .and_then(|roots| roots.into_iter().min())
        .map(|first_commit| local_id(&first_commit)))
}

fn remote_id(git: &Git, folder: &Path, remotes: &[String]) -> Result<Option<RepoId>, GitError> {
    let Some(remote) = pick_remote(remotes) else {
        return Ok(None);
    };
    let url = git.read_lines(folder, &["remote", "get-url", remote])?;
    Ok(url
        .and_then(|lines| lines.into_iter().next())
        .and_then(|url| from_remote_url(&url)))
}

pub fn pick_remote(remotes: &[String]) -> Option<&str> {
    if remotes.iter().any(|name| name == ORIGIN) {
        return Some(ORIGIN);
    }
    remotes
        .iter()
        .filter(|name| *name != UPSTREAM)
        .min()
        .map(String::as_str)
}

pub fn from_remote_url(url: &str) -> Option<RepoId> {
    let parsed = gix_url::parse(url).ok()?;
    if parsed.scheme == Scheme::File {
        return None;
    }
    let host = parsed.host()?.to_lowercase();
    let path = String::from_utf8_lossy(parsed.path_query_fragment().path).to_lowercase();
    let parts = std::iter::once(host.as_str()).chain(repo_path_parts(&path));
    let safe: Vec<String> = parts.map(safe_part).collect();
    Some(RepoId(safe.join("/")))
}

fn repo_path_parts(path: &str) -> impl Iterator<Item = &str> {
    let trimmed = path.trim_matches('/');
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    trimmed.split('/').filter(|part| !part.is_empty())
}

pub fn local_id(first_commit: &str) -> RepoId {
    RepoId(format!("{LOCAL_HOST}/{}", safe_part(first_commit)))
}

fn safe_part(part: &str) -> String {
    if part == "." || part == ".." {
        return part.bytes().map(percent_encoded).collect();
    }
    part.bytes()
        .map(|byte| {
            if is_safe(byte) {
                char::from(byte).to_string()
            } else {
                percent_encoded(byte)
            }
        })
        .collect()
}

fn is_safe(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'~')
}

fn percent_encoded(byte: u8) -> String {
    format!("%{byte:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(url: &str) -> Option<String> {
        from_remote_url(url).map(|id| id.0)
    }

    fn names(remotes: &[&str]) -> Vec<String> {
        remotes.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn the_tdd_examples() {
        let examples = [
            ("git@github.com:acme/api.git", "github.com/acme/api"),
            ("https://github.com/Acme/API", "github.com/acme/api"),
            (
                "ssh://git@github.com:22/acme/api.git/",
                "github.com/acme/api",
            ),
            (
                "https://user@gitlab.com/group/sub/api",
                "gitlab.com/group/sub/api",
            ),
        ];
        for (url, expected) in examples {
            assert_eq!(id(url).as_deref(), Some(expected), "{url}");
        }
    }

    #[test]
    fn ssh_and_https_remotes_of_one_repo_match() {
        let ssh = id("git@git.example.com:team/api.git");
        let https = id("https://git.example.com:8443/team/api");
        assert_eq!(ssh.as_deref(), Some("git.example.com/team/api"));
        assert_eq!(ssh, https);
    }

    #[test]
    fn drops_the_user_and_password() {
        assert_eq!(
            id("https://user:example-password@example.com/team/api.git").as_deref(),
            Some("example.com/team/api")
        );
    }

    #[test]
    fn a_local_path_has_no_remote_id() {
        assert_eq!(id("/srv/git/api.git"), None);
        assert_eq!(id("file:///srv/git/api.git"), None);
        assert_eq!(id("../api"), None);
    }

    #[test]
    fn encodes_unsafe_bytes() {
        assert_eq!(
            id("https://example.com/team/my%20api").as_deref(),
            Some("example.com/team/my%20api")
        );
        assert_eq!(
            id("https://example.com/team/caf%C3%A9").as_deref(),
            Some("example.com/team/caf%C3%A9")
        );
    }

    #[test]
    fn no_part_can_climb_out_of_the_folder() {
        assert_eq!(safe_part(".."), "%2E%2E");
        assert_eq!(safe_part("."), "%2E");
        assert_eq!(
            id("ssh://git@example.com/team//api").as_deref(),
            Some("example.com/team/api")
        );
    }

    #[test]
    fn a_local_repo_id_uses_the_first_commit() {
        assert_eq!(local_id("9f2c4e1").0, "local/9f2c4e1");
    }

    #[test]
    fn picks_origin_first() {
        let remotes = names(&["fork", "origin", "upstream"]);
        assert_eq!(pick_remote(&remotes), Some("origin"));
    }

    #[test]
    fn with_no_origin_picks_the_first_name_but_never_upstream() {
        assert_eq!(pick_remote(&names(&["mirror", "backup"])), Some("backup"));
        assert_eq!(pick_remote(&names(&["upstream", "zfork"])), Some("zfork"));
        assert_eq!(pick_remote(&names(&["upstream"])), None);
        assert_eq!(pick_remote(&[]), None);
    }
}
