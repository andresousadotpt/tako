use std::path::{Path, PathBuf};
use std::{env, fs};

use tako_platform::caller::AuditToken;

use super::{AppRule, Program, Refusal, TEAM_ID};

pub const COPIES: &str = "Library/Application Support/tako/development";
const APP_PROGRAM: &str = "tako-app";
const NOTIFIER_PROGRAM: &str = "tako Notifier.app/Contents/MacOS/tako-notifier";
const _: () = assert!(
    TEAM_ID.is_none(),
    "a build with TAKO_TEAM_ID can't hold the check for development builds"
);

pub fn next_to_takod(program: Program) -> AppRule {
    env::current_exe()
        .ok()
        .zip(env::home_dir())
        .and_then(|(takod, home)| in_the_copy(program, &takod, &home))
        .map_or(AppRule::InBuildFolder, AppRule::Development)
}

fn in_the_copy(program: Program, takod: &Path, home: &Path) -> Option<PathBuf> {
    let takod = fs::canonicalize(takod).ok()?;
    let copies = fs::canonicalize(home).ok()?.join(COPIES);
    let copy = takod.parent()?;
    (copy.parent()? == copies).then(|| copy.join(path_of(program)))
}

fn path_of(program: Program) -> &'static str {
    match program {
        Program::App => APP_PROGRAM,
        Program::Notifier => NOTIFIER_PROGRAM,
    }
}

pub fn check_app(caller: &AuditToken, app: &Path) -> Result<(), Refusal> {
    let program = fs::canonicalize(caller.program()?)?;
    if !fs::canonicalize(app).is_ok_and(|app| app == program) {
        return Err(Refusal::NotTheDevelopmentApp(
            "the program isn't the app next to takod",
        ));
    }
    if caller.runs_only_signed_code()? {
        Ok(())
    } else {
        Err(Refusal::NotTheDevelopmentApp(
            "the app isn't signed, or lets other code in",
        ))
    }
}

pub fn check_this_process(caller: &AuditToken) -> Result<(), Refusal> {
    if caller.process_id() == std::process::id() {
        Ok(())
    } else {
        Err(Refusal::because("the caller isn't this process"))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tako_platform::sandbox::PathRule;

    use super::*;
    use crate::agents::profile::parse;
    use crate::agents::shipped::SHIPPED;
    use crate::bots::sandbox::tests::folders;
    use crate::bots::sandbox::{bot_policy, mcp_server_policy};

    fn covers(rule: &PathRule, path: &Path) -> bool {
        match rule {
            PathRule::Folder(folder) => path.starts_with(folder),
            PathRule::File(file) => path == file,
            PathRule::Prefix(prefix) => path
                .to_string_lossy()
                .starts_with(&*prefix.to_string_lossy()),
        }
    }

    #[test]
    fn no_bot_can_write_to_the_folder_for_copies() {
        let folders = folders();
        let copies = folders.home.join(COPIES);
        let mut policies = vec![mcp_server_policy(&folders)];
        for shipped in &SHIPPED {
            let profile = parse(Path::new(shipped.profile.name), shipped.profile.text).unwrap();
            let needs = profile.sandbox.unwrap().bot;
            policies.push(bot_policy(&needs, &folders, &[]).unwrap());
        }
        for policy in policies {
            for rule in policy.writes.iter().chain(&policy.except) {
                let is_open = copies.ancestors().any(|folder| covers(rule, folder));
                assert!(!is_open, "{rule:?}");
            }
        }
    }

    fn takod_in(folder: &Path) -> PathBuf {
        fs::create_dir_all(folder).unwrap();
        let takod = folder.join("takod");
        fs::write(&takod, "").unwrap();
        takod
    }

    #[test]
    fn only_a_takod_in_the_folder_for_copies_has_an_app() {
        let home = tempfile::tempdir().unwrap();
        let copies = home.path().join(COPIES);
        let copy = copies.join("a1b2");
        let takod = takod_in(&copy);
        let copy = fs::canonicalize(copy).unwrap();
        for (program, path) in [
            (Program::App, APP_PROGRAM),
            (Program::Notifier, NOTIFIER_PROGRAM),
        ] {
            let found = in_the_copy(program, &takod, home.path());
            assert_eq!(found, Some(copy.join(path)));
        }
        for folder in [
            home.path().join("repos/tako/target/debug"),
            copies.clone(),
            copies.join("a1b2/deeper"),
        ] {
            let takod = takod_in(&folder);
            assert_eq!(in_the_copy(Program::App, &takod, home.path()), None);
        }
    }

    #[test]
    fn a_link_from_the_folder_for_copies_to_a_repo_has_no_app() {
        let home = tempfile::tempdir().unwrap();
        let repo = home.path().join("repos/tako");
        takod_in(&repo.join("a1b2"));
        let copies = home.path().join(COPIES);
        fs::create_dir_all(copies.parent().unwrap()).unwrap();
        symlink(&repo, &copies).unwrap();
        let takod = copies.join("a1b2/takod");
        assert!(takod.is_file());
        assert_eq!(in_the_copy(Program::App, &takod, home.path()), None);
    }
}
