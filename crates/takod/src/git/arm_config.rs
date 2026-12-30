use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use blake3::Hash;

use super::arm_folders::Stamp;
use super::{Git, GitError, LOCAL_LIMIT, ignore_inherited_repo, run};

const LIST: [&str; 4] = ["--no-includes", "--null", "--list", "--file"];
const CORE: [&str; 7] = [
    "repositoryformatversion",
    "filemode",
    "bare",
    "logallrefupdates",
    "symlinks",
    "ignorecase",
    "precomposeunicode",
];
const EXTENSIONS: [&str; 2] = ["objectformat", "refstorage"];
const YOU: [&str; 2] = ["name", "email"];
const GIT_LFS: [(&str, &str); 6] = [
    ("clean", "git-lfs clean -- %f"),
    ("smudge", "git-lfs smudge -- %f"),
    ("smudge", "git-lfs smudge --skip -- %f"),
    ("process", "git-lfs filter-process"),
    ("process", "git-lfs filter-process --skip"),
    ("required", "true"),
];
const GIT_LFS_SERVER: [(&str, &str); 3] = [
    ("access", "basic"),
    ("locksverify", "true"),
    ("locksverify", "false"),
];
const FETCHES_TAGS: [&str; 2] = ["--no-tags", "--tags"];
const GIT_CONNECTS_ITSELF: [&str; 8] = [
    "http", "https", "ssh", "git", "file", "git+ssh", "ssh+git", "ftp",
];
const NEVER_SAVED: [&str; 3] = ["include", "includeif", "hook"];
const NEVER_SAVED_VARIABLES: [(&str, &str); 2] =
    [("core", "worktree"), ("extensions", "worktreeconfig")];
const NO_TEXT: u64 = u64::MAX;
const LONGEST_SHOWN_NAME: usize = 60;
const HIDDEN: &str = "…";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    section: String,
    subsection: Option<String>,
    variable: String,
    value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    NoFile,
    NotAFile,
    Settings(Vec<Setting>, Stamp),
}

pub fn read(git: &Git, config: &Path) -> Result<Read, GitError> {
    let before = match stamp_of(config)? {
        Ok(stamp) => stamp,
        Err(no_stamp) => return Ok(no_stamp),
    };
    let printed = list(git, config)?;
    match stamp_of(config)? {
        Ok(after) if after == before => Ok(Read::Settings(settings_in(&printed), before)),
        _ => Err(changed_during_the_read(config)),
    }
}

pub fn stamp_of(config: &Path) -> Result<Result<Stamp, Read>, GitError> {
    match fs::symlink_metadata(config) {
        Ok(found) if found.is_file() => Ok(Ok(Stamp::from(&found))),
        Ok(_) => Ok(Err(Read::NotAFile)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Err(Read::NoFile)),
        Err(error) => Err(GitError::Files(error)),
    }
}

fn list(git: &Git, config: &Path) -> Result<Vec<u8>, GitError> {
    let mut command = Command::new(&git.program);
    ignore_inherited_repo(&mut command);
    command
        .args(["-C", "/", "config"])
        .args(LIST)
        .arg(config)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    run(&mut command, &["config", "--list"], None, LOCAL_LIMIT)
}

fn changed_during_the_read(config: &Path) -> GitError {
    GitError::Files(std::io::Error::other(format!(
        "{} changed while tako read it. Try again.",
        config.display()
    )))
}

fn settings_in(printed: &[u8]) -> Vec<Setting> {
    printed
        .split(|byte| *byte == 0)
        .filter(|one| !one.is_empty())
        .map(|one| Setting::of(&String::from_utf8_lossy(one)))
        .collect()
}

impl Setting {
    fn of(printed: &str) -> Setting {
        let (name, value) = match printed.split_once('\n') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (printed, None),
        };
        let (section, rest) = name.split_once('.').unwrap_or((name, ""));
        let (subsection, variable) = match rest.rsplit_once('.') {
            Some((subsection, variable)) => (Some(subsection.to_string()), variable),
            None => (None, rest),
        };
        Setting {
            section: section.to_string(),
            subsection,
            variable: variable.to_string(),
            value,
        }
    }

    fn parts(&self) -> [Option<&str>; 4] {
        [
            Some(&self.section),
            self.subsection.as_deref(),
            Some(&self.variable),
            self.value.as_deref(),
        ]
    }

    pub fn hash(&self, key: &Hash) -> String {
        let mut hasher = blake3::Hasher::new_keyed(key.as_bytes());
        for part in self.parts() {
            let length = part.map_or(NO_TEXT, |part| part.len() as u64);
            hasher.update(&length.to_le_bytes());
            hasher.update(part.unwrap_or_default().as_bytes());
        }
        hasher.finalize().to_hex().to_string()
    }

    pub fn can_be_saved(&self) -> bool {
        let (section, variable) = (self.section.as_str(), self.variable.as_str());
        let is_exact = |part: &str| !part.contains(char::REPLACEMENT_CHARACTER);
        !NEVER_SAVED.contains(&section)
            && !NEVER_SAVED_VARIABLES.contains(&(section, variable))
            && self.parts().into_iter().flatten().all(is_exact)
    }

    pub fn is_allowed(&self) -> bool {
        let variable = self.variable.as_str();
        let value = self.value.as_deref();
        let is_one_of =
            |known: &[(&str, &str)]| value.is_some_and(|value| known.contains(&(variable, value)));
        match (self.section.as_str(), self.subsection.as_deref()) {
            ("core", None) => CORE.contains(&variable),
            ("extensions", None) => EXTENSIONS.contains(&variable),
            ("user", None) => YOU.contains(&variable),
            ("remote", Some(_)) => match variable {
                "url" => value.is_some_and(git_connects_itself),
                "fetch" | "gh-resolved" => true,
                "tagopt" => value.is_some_and(|value| FETCHES_TAGS.contains(&value)),
                _ => false,
            },
            ("branch", Some(_)) => match variable {
                "remote" => value.is_some_and(git_connects_itself),
                "merge" | "rebase" | "vscode-merge-base" => true,
                _ => false,
            },
            ("filter", Some("lfs")) => is_one_of(&GIT_LFS),
            ("lfs", None) => is_one_of(&[("repositoryformatversion", "0")]),
            ("lfs", Some(_)) => is_one_of(&GIT_LFS_SERVER),
            _ => false,
        }
    }
}

fn git_connects_itself(url: &str) -> bool {
    let is_in_a_scheme = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
    let end = url
        .find(|letter| !is_in_a_scheme(letter))
        .unwrap_or(url.len());
    let (scheme, rest) = url.split_at(end);
    let has_a_scheme = rest.starts_with("://");
    let is_known = GIT_CONNECTS_ITSELF
        .iter()
        .any(|known| known.eq_ignore_ascii_case(scheme));
    !rest.starts_with("::") && (!has_a_scheme || is_known)
}

impl fmt::Display for Setting {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let subsection = self.subsection.as_deref();
        let parts = [Some(&*self.section), subsection, Some(&*self.variable)];
        for (number, part) in parts.into_iter().flatten().enumerate() {
            if number > 0 {
                formatter.write_str(".")?;
            }
            formatter.write_str(if is_a_plain_name(part) { part } else { HIDDEN })?;
        }
        Ok(())
    }
}

fn is_a_plain_name(part: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_./".contains(letter);
    part.len() <= LONGEST_SHOWN_NAME && part.chars().all(is_plain)
}

#[cfg(test)]
mod tests {
    use super::super::test_repo::{self, TestRepo};
    use super::*;

    fn refused(printed: &[&str]) -> Vec<String> {
        let all = printed.join("\0");
        settings_in(all.as_bytes())
            .iter()
            .filter(|setting| !setting.is_allowed())
            .map(ToString::to_string)
            .collect()
    }

    fn settings_of(repo: &TestRepo) -> Vec<Setting> {
        match read(&test_repo::git(), &repo.path().join(".git/config")).unwrap() {
            Read::Settings(settings, _) => settings,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn everything_a_new_repo_has_is_allowed() {
        let repo = TestRepo::with_a_commit();
        repo.git(&["config", "user.name", "Example"]);
        repo.git(&["remote", "add", "origin", "git@github.com:acme/api.git"]);
        for (name, value) in [
            ("branch.main.remote", "origin"),
            ("branch.main.merge", "refs/heads/main"),
            ("branch.main.rebase", "true"),
        ] {
            repo.git(&["config", name, value]);
        }
        let settings = settings_of(&repo);
        assert!(settings.len() > 8);
        assert!(settings.iter().all(Setting::is_allowed), "{settings:?}");
    }

    #[test]
    fn the_base_branch_vs_code_saves_is_allowed() {
        assert!(refused(&["branch.main.vscode-merge-base\norigin/main"]).is_empty());
        assert_eq!(refused(&["core.vscode-merge-base\nmain"]).len(), 1);
    }

    #[test]
    fn the_repo_github_cli_saves_is_allowed() {
        assert!(refused(&["remote.origin.gh-resolved\nbase"]).is_empty());
        assert!(refused(&["remote.origin.gh-resolved\nacme/api"]).is_empty());
        assert_eq!(refused(&["branch.main.gh-resolved\nbase"]).len(), 1);
    }

    #[test]
    fn a_clone_with_no_tags_is_allowed() {
        let original = TestRepo::with_a_commit();
        let clone = TestRepo::new();
        let from = original.path().to_string_lossy();
        clone.git(&["clone", "--quiet", "--no-tags", &from, "copy"]);
        let config = clone.path().join("copy/.git/config");
        let Read::Settings(settings, _) = read(&test_repo::git(), &config).unwrap() else {
            panic!("no settings");
        };
        assert!(settings.contains(&Setting::of("remote.origin.tagopt\n--no-tags")));
        assert!(settings.iter().all(Setting::is_allowed), "{settings:?}");
    }

    #[test]
    fn tagopt_is_allowed_only_with_a_value_git_knows() {
        assert!(refused(&["remote.origin.tagopt\n--tags"]).is_empty());
        for other in [
            "remote.origin.tagopt",
            "remote.origin.tagopt\n",
            "remote.origin.tagopt\n--upload-pack=planted",
        ] {
            assert_eq!(refused(&[other]).len(), 1, "{other}");
        }
    }

    #[test]
    fn git_lfs_is_allowed_only_with_its_own_commands() {
        let own = [
            "lfs.repositoryformatversion\n0",
            "lfs.https://example.com/api.git/info/lfs.access\nbasic",
            "lfs.https://example.com/api.git/info/lfs.locksverify\ntrue",
            "filter.lfs.smudge\ngit-lfs smudge -- %f",
            "filter.lfs.process\ngit-lfs filter-process",
            "filter.lfs.required\ntrue",
            "filter.lfs.clean\ngit-lfs clean -- %f",
        ];
        assert!(refused(&own).is_empty());
        let others = [
            "filter.lfs.clean\ngit-lfs clean -- %f; touch ran",
            "filter.lfs.process\n./git-lfs filter-process",
            "filter.LFS.clean\ngit-lfs clean -- %f",
            "lfs.customtransfer.planted.path\n./planted",
            "lfs.standalonetransferagent\nplanted",
        ];
        assert_eq!(refused(&others).len(), others.len());
    }

    #[test]
    fn a_setting_that_can_run_a_program_is_refused() {
        for name in [
            "core.hookspath",
            "core.worktree",
            "core.fsmonitor",
            "core.sshcommand",
            "core.attributesfile",
            "core.pager",
            "core.bare.x",
            "extensions.worktreeconfig",
            "extensions.partialclone",
            "include.path",
            "includeif.gitdir:/.path",
            "remote.origin.uploadpack",
            "remote.origin.receivepack",
            "remote.origin.promisor",
            "remote.origin.pushurl",
            "remote.origin.vcs",
            "remote.url",
            "branch.main.mergeoptions",
            "filter.planted.clean",
            "diff.planted.textconv",
            "merge.planted.driver",
            "credential.helper",
            "gpg.program",
            "hook.planted.command",
            "alias.status",
            "protocol.ext.allow",
            "submodule.mod.update",
            "url.git@example.com:.insteadof",
        ] {
            assert_eq!(refused(&[&format!("{name}\ntrue")]).len(), 1, "{name}");
            assert_eq!(refused(&[name]).len(), 1, "{name} with no value");
        }
    }

    #[test]
    fn a_url_that_starts_a_helper_is_refused() {
        for url in [
            "https://github.com/acme/api.git",
            "git@github.com:acme/api.git",
            "ssh://git@example.com:2222/acme/api",
            "ssh://git@[::1]/acme/api",
            "/srv/git/api.git",
            "../api",
        ] {
            assert!(git_connects_itself(url), "{url}");
        }
        for url in [
            "ext::sh -c touch% ran",
            "EXT::sh -c touch% ran",
            "fd::17",
            "::address",
            "ext://sh",
            "planted://example.com",
        ] {
            assert!(!git_connects_itself(url), "{url}");
        }
    }

    #[test]
    fn a_refused_setting_shows_no_value_and_no_address() {
        let shown = refused(&[
            "core.sshcommand\nssh -i secret",
            "http.https://sam:token@example.com/.extraheader\nsecret",
            "filter.planted\u{1b}[31m.clean\nsecret",
        ]);
        assert_eq!(
            shown,
            ["core.sshcommand", "http.….extraheader", "filter.….clean"]
        );
    }

    #[test]
    fn an_include_is_listed_and_not_followed() {
        let repo = TestRepo::new();
        let more = repo.write("more", "[core]\n\thooksPath = planted\n");
        repo.git(&["config", "include.path", &more.to_string_lossy()]);
        let names: Vec<String> = settings_of(&repo)
            .iter()
            .filter(|setting| !setting.is_allowed())
            .map(ToString::to_string)
            .collect();
        assert_eq!(names, ["include.path"]);
    }

    #[test]
    fn a_hash_tells_each_part_and_the_key_apart() {
        let key = blake3::hash(b"one");
        let hash = |printed: &str| Setting::of(printed).hash(&key);
        let same = [
            "filter.a.clean\nb",
            "filter.a.clean\nbc",
            "filter.a.clean\n",
            "filter.a.clean",
            "filter.a.cleanb\n",
            "filter.clean\nb",
            "filter..clean\nb",
        ];
        let all: std::collections::BTreeSet<String> = same.iter().map(|one| hash(one)).collect();
        assert_eq!(all.len(), same.len());
        assert_eq!(hash(same[0]), hash(same[0]));
        let other_key = blake3::hash(b"two");
        assert_ne!(Setting::of(same[0]).hash(&other_key), hash(same[0]));
    }

    #[test]
    fn a_setting_that_changes_more_than_itself_is_never_saved() {
        for printed in [
            "include.path\nmore",
            "includeif.gitdir:/.path\nmore",
            "hook.planted.command\ntrue",
            "core.worktree\n/elsewhere",
            "extensions.worktreeconfig\ntrue",
            "filter.planted.clean\n\u{fffd}",
        ] {
            assert!(!Setting::of(printed).can_be_saved(), "{printed}");
        }
        assert!(Setting::of("core.hookspath\n.husky").can_be_saved());
    }
}
