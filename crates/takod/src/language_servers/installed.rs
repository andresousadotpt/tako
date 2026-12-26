use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use tako_protocol::language_server::Language;

use super::list;
use crate::agents::env::AgentEnv;
use crate::agents::run::run_within;
use crate::agents::start::StartPlan;
use crate::git::ignore_inherited_repo;

pub fn find(
    language: Language,
    your_path: &AgentEnv,
    never_from: &[PathBuf],
    folder: &Path,
    limit: Duration,
) -> Option<StartPlan> {
    let never_from: Vec<PathBuf> = never_from
        .iter()
        .filter_map(|folder| fs::canonicalize(folder).ok())
        .collect();
    let env = AgentEnv {
        path: safe_path(your_path, &never_from),
        ..AgentEnv::default()
    };
    let program = env.find(Path::new(list::program(language)))?;
    let real_program = fs::canonicalize(&program).ok()?;
    if is_inside(&real_program, &never_from) {
        return None;
    }
    let version = version(&list::version_plan(&program, &env.path), folder, limit)?;
    list::is_new_enough(language, &version).then(|| list::start_plan(language, &program, &env.path))
}

fn safe_path(your_path: &AgentEnv, never_from: &[PathBuf]) -> OsString {
    let folders = env::split_paths(&your_path.path).filter(|folder| {
        folder.is_absolute()
            && fs::canonicalize(folder).is_ok_and(|real| !is_inside(&real, never_from))
    });
    env::join_paths(folders).unwrap_or_default()
}

fn is_inside(path: &Path, folders: &[PathBuf]) -> bool {
    folders.iter().any(|folder| path.starts_with(folder))
}

fn version(plan: &StartPlan, folder: &Path, limit: Duration) -> Option<String> {
    let mut command = Command::new(&plan.program);
    ignore_inherited_repo(&mut command);
    command
        .args(&plan.args)
        .envs(plan.env.iter().map(|(name, value)| (name, value)))
        .current_dir(folder);
    let finished = run_within(&mut command, limit)
        .inspect_err(|error| tracing::info!(?error, "a language server has no version"))
        .ok()?;
    finished.status.success().then_some(finished.stdout)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    const LIMIT: Duration = Duration::from_secs(20);

    struct Mac {
        _folder: tempfile::TempDir,
        root: PathBuf,
    }

    fn mac() -> Mac {
        let folder = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        fs::create_dir(root.join("api")).unwrap();
        Mac {
            _folder: folder,
            root,
        }
    }

    impl Mac {
        fn program(&self, path: &str, script: &str) -> PathBuf {
            let path = self.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        fn find(&self, language: Language, entries: &[PathBuf]) -> Option<StartPlan> {
            let env = AgentEnv {
                path: env::join_paths(entries).unwrap(),
                ..AgentEnv::default()
            };
            let api = self.root.join("api");
            find(language, &env, std::slice::from_ref(&api), &api, LIMIT)
        }
    }

    #[test]
    fn a_program_on_your_path_is_found_with_its_arguments() {
        let mac = mac();
        let program = mac.program("bin/tsc", "echo Version 7.1.2");
        let plan = mac
            .find(Language::Typescript, &[mac.root.join("bin")])
            .unwrap();
        assert_eq!(plan.program, program);
        assert_eq!(plan.args, ["--lsp", "--stdio"]);
    }

    #[test]
    fn a_program_that_fails_or_is_too_old_isnt_installed() {
        let mac = mac();
        let bin = [mac.root.join("bin")];
        assert_eq!(mac.find(Language::Rust, &bin), None);
        mac.program("bin/rust-analyzer", "exit 1");
        mac.program("bin/tsc", "echo Version 6.0.3");
        assert_eq!(mac.find(Language::Rust, &bin), None);
        assert_eq!(mac.find(Language::Typescript, &bin), None);
    }

    #[test]
    fn a_program_in_the_sessions_folder_is_never_used() {
        let mac = mac();
        let inside = mac.program("api/node_modules/.bin/tsc", "echo Version 7.1.2");
        let folder = inside.parent().unwrap().to_path_buf();
        symlink(&folder, mac.root.join("linked")).unwrap();
        mac.program("bin/other", "true");
        symlink(&inside, mac.root.join("bin/tsc")).unwrap();
        for entry in [folder, mac.root.join("linked"), mac.root.join("bin")] {
            assert_eq!(mac.find(Language::Typescript, &[entry]), None);
        }
    }

    #[test]
    fn a_relative_entry_is_left_out_of_the_path_it_gets() {
        let mac = mac();
        mac.program("bin/tsc", "echo Version 7.1.2");
        let entries = [PathBuf::from("."), PathBuf::new(), mac.root.join("bin")];
        let plan = mac.find(Language::Typescript, &entries).unwrap();
        let path = &plan.env[0].1;
        assert_eq!(*path, mac.root.join("bin").into_os_string());
    }

    #[test]
    fn a_home_folder_in_git_keeps_its_programs() {
        let mac = mac();
        fs::create_dir(mac.root.join(".git")).unwrap();
        mac.program(".cargo/bin/rust-analyzer", "echo rust-analyzer 1");
        let bin = mac.root.join(".cargo/bin");
        assert!(mac.find(Language::Rust, &[bin]).is_some());
    }
}
