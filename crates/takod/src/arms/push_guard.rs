use std::ffi::OsString;
use std::iter;

use crate::agents::start::StartPlan;

const VARIABLE: &str = "GIT_CONFIG_PARAMETERS";
const EVERY_URL: (&str, &str) = ("only-takod-pushes://", "");
const LOCAL_FOLDERS: [&str; 4] = ["/", "./", "../", "file://"];

pub fn with_push_guard(mut plan: StartPlan) -> StartPlan {
    let settings: Vec<String> = iter::once(EVERY_URL)
        .chain(LOCAL_FOLDERS.map(|folder| (folder, folder)))
        .map(|(to, from)| format!("'url.{to}.pushInsteadOf'='{from}'"))
        .collect();
    let value = OsString::from(settings.join(" "));
    plan.env.push((VARIABLE.to_string(), value));
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{TestRepo, git_command};

    const URLS: [&str; 5] = [
        "https://git.example.com/acme/api.git",
        "http://git.example.com/acme/api.git",
        "ssh://git@git.example.com/acme/api.git",
        "git@git.example.com:acme/api.git",
        "work:acme/api.git",
    ];

    fn guard() -> Vec<(String, OsString)> {
        let plan = StartPlan {
            program: "fake-agent".into(),
            args: Vec::new(),
            env: Vec::new(),
            meta: serde_json::Map::new(),
        };
        with_push_guard(plan).env
    }

    #[test]
    fn a_push_fails_in_git_before_it_reaches_the_remote() {
        let repo = TestRepo::with_a_commit();
        repo.git(&["remote", "add", "origin", URLS[0]]);
        for url in URLS {
            repo.git(&["remote", "set-url", "origin", url]);
            let output = git_command(repo.path(), &["push", "origin", "main"])
                .envs(guard())
                .output()
                .unwrap();
            let message = String::from_utf8_lossy(&output.stderr);
            assert!(!output.status.success(), "{url}");
            assert!(message.contains("only-takod-pushes"), "{message}");
        }
    }

    #[test]
    fn every_fetch_url_stays_the_same() {
        let repo = TestRepo::with_a_commit();
        repo.git(&["remote", "add", "origin", URLS[0]]);
        for url in URLS {
            repo.git(&["remote", "set-url", "origin", url]);
            let output = git_command(repo.path(), &["remote", "get-url", "origin"])
                .envs(guard())
                .output()
                .unwrap();
            assert!(output.status.success());
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), url);
        }
    }

    #[test]
    fn a_remote_in_a_local_folder_works_as_before() {
        let repo = TestRepo::with_a_commit();
        let remote = TestRepo::bare();
        let path = remote.path().to_string_lossy().into_owned();
        repo.git(&["remote", "add", "origin", &path]);
        for url in [path.clone(), format!("file://{path}")] {
            repo.git(&["remote", "set-url", "origin", &url]);
            for action in [["push", "origin", "main"], ["fetch", "origin", "main"]] {
                let output = git_command(repo.path(), &action)
                    .envs(guard())
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{url}: {output:?}");
            }
        }
    }
}
