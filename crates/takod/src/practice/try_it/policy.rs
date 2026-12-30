use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tako_platform::sandbox::{Command, Outside, PathRule, SandboxPolicy, device_writes};

use crate::sandbox_rules::{PROFILE_FILE, TMP_FOLDER, hidden, metadata_folders, temp_env};

pub const COPY: &str = "copy";
const EMPTY_HOME: &str = "home";
const KEYCHAINS: &str = "Library/Keychains";
const LOGIN_FOLDERS: [&str; 7] = [
    ".azure",
    ".config/gcloud",
    ".config/git",
    ".docker",
    ".kube",
    ".password-store",
    ".terraform.d",
];
const LOGIN_FILES: [&str; 6] = [
    ".gem/credentials",
    ".git-credentials",
    ".netrc",
    ".npmrc",
    ".pypirc",
    ".vault-token",
];
const SHELL: &str = "/bin/bash";
const PLAIN_SHELL: [&str; 6] = ["--noprofile", "--norc", "-e", "-o", "pipefail", "-c"];
const LANGUAGE: &str = "en_US.UTF-8";
const TOOL_FOLDERS: [(&str, &str); 2] = [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestFolders {
    pub home: PathBuf,
    pub tako_home: PathBuf,
    pub own: PathBuf,
    pub repo_folders: Vec<PathBuf>,
}

impl TestFolders {
    pub fn copy(&self) -> PathBuf {
        self.own.join(COPY)
    }

    pub fn tmp(&self) -> PathBuf {
        self.own.join(TMP_FOLDER)
    }

    pub fn empty_home(&self) -> PathBuf {
        self.tmp().join(EMPTY_HOME)
    }
}

pub fn test_policy(folders: &TestFolders) -> SandboxPolicy {
    let own = vec![folders.copy(), folders.tmp()];
    let mut writes: Vec<PathRule> = own.iter().cloned().map(PathRule::Folder).collect();
    writes.extend(device_writes());
    let mut hidden = hidden(&folders.home, &folders.tako_home);
    hidden.push(PathRule::Folder(folders.home.join(KEYCHAINS)));
    hidden.extend(LOGIN_FOLDERS.map(|folder| PathRule::Folder(folders.home.join(folder))));
    hidden.extend(LOGIN_FILES.map(|file| PathRule::File(folders.home.join(file))));
    hidden.extend(folders.repo_folders.iter().cloned().map(PathRule::Folder));
    SandboxPolicy {
        profile_file: folders.own.join(PROFILE_FILE),
        writes,
        hidden,
        folders: metadata_folders(&folders.tako_home, &own),
        readable: own,
        outside: Outside::Closed,
        ..SandboxPolicy::default()
    }
}

pub fn test_command(line: &str, path: &OsString, folders: &TestFolders) -> Command {
    let mut args = PLAIN_SHELL.map(str::to_string).to_vec();
    args.push(line.to_string());
    let mut env = vec![
        ("PATH".to_string(), path.clone()),
        ("LANG".to_string(), LANGUAGE.into()),
        ("HOME".to_string(), folders.empty_home().into()),
    ];
    let temp = temp_env(&folders.tmp());
    env.extend(temp.into_iter().map(|(name, value)| (name, value.into())));
    let tools = TOOL_FOLDERS.map(|(name, folder)| (name.to_string(), folders.home.join(folder)));
    let installed = tools.into_iter().filter(|(_, folder)| folder.is_dir());
    env.extend(installed.map(|(name, folder)| (name, folder.into())));
    Command {
        program: Path::new(SHELL).to_path_buf(),
        args,
        env,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/Users/example";
    const TAKO: &str = "/Users/example/.tako";
    const OWN: &str = "/Users/example/.tako/tries/1";
    const REPO: &str = "/Users/example/repos/api";

    fn folders() -> TestFolders {
        TestFolders {
            home: PathBuf::from(HOME),
            tako_home: PathBuf::from(TAKO),
            own: PathBuf::from(OWN),
            repo_folders: vec![PathBuf::from(REPO)],
        }
    }

    #[test]
    fn a_test_writes_only_to_its_copy_and_its_temp_folder() {
        let policy = test_policy(&folders());
        let own = [Path::new(OWN).join("copy"), Path::new(OWN).join("tmp")];
        let mut expected: Vec<PathRule> = own.iter().cloned().map(PathRule::Folder).collect();
        expected.extend(device_writes());
        assert_eq!(policy.writes, expected);
        assert_eq!(policy.readable, own);
        for folder in &own {
            assert!(!policy.profile_file.starts_with(folder));
        }
    }

    #[test]
    fn a_test_sees_no_secrets_no_keychain_not_the_rest_of_tako_and_not_your_repo() {
        let hidden = test_policy(&folders()).hidden;
        for folder in [
            "/Users/example/.ssh",
            "/Users/example/.aws",
            "/Users/example/.gnupg",
            "/Users/example/Library/Keychains",
            "/Users/example/.kube",
            "/Users/example/.docker",
            TAKO,
            REPO,
        ] {
            let rule = PathRule::Folder(PathBuf::from(folder));
            assert!(hidden.contains(&rule), "{folder}");
        }
        assert_eq!(test_policy(&folders()).outside, Outside::Closed);
    }

    #[test]
    fn a_test_gets_only_these_variables() {
        let command = test_command("npm test", &OsString::from("/usr/bin"), &folders());
        let names: Vec<&str> = command.env.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["PATH", "LANG", "HOME", "TMPDIR", "TMPPREFIX"]);
        let home = &command.env[2].1;
        assert!(Path::new(home).starts_with(Path::new(OWN).join("tmp")));
        assert_eq!(command.args.last().unwrap(), "npm test");
        assert!(command.args.contains(&"--noprofile".to_string()));
        assert!(command.args.contains(&"--norc".to_string()));
    }
}
