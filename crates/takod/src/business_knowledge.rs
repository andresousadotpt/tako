pub mod agent;
pub mod file;
pub mod find;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::{fs, io};

use tako_protocol::business_knowledge::RuleToKeep;
use tako_protocol::storage::RepoId;
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;

use find::{rules_in, shares_a_word, telling_words};

const MOST_DOCS: usize = 200;
const LARGEST_DOC: u64 = 256 * 1024;
const MARKDOWN: &str = "md";

#[derive(Default)]
pub struct Offers {
    last: Mutex<HashMap<SessionId, Option<TaskId>>>,
}

impl Offers {
    pub fn is_the_first_of(&self, session: &SessionId, task: Option<TaskId>) -> bool {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if last.get(session) == Some(&task) {
            return false;
        }
        last.insert(session.clone(), task);
        true
    }
}

pub struct RepoToRead {
    pub repo: RepoId,
    pub folder: PathBuf,
    pub files: Vec<String>,
}

pub fn rule_to_keep(
    home: &Path,
    prompt: &str,
    repos: &[RepoToRead],
) -> io::Result<Option<RuleToKeep>> {
    let rules = rules_in(prompt);
    if rules.is_empty() {
        return Ok(None);
    }
    for own in repos {
        let kept = file::read(home, &own.repo)?;
        for rule in &rules {
            let rule = file::on_one_line(rule);
            if !file::has(&kept, &rule) && is_about(own, &kept, &rule) {
                let repo = own.repo.clone();
                return Ok(Some(RuleToKeep { repo, rule }));
            }
        }
    }
    Ok(None)
}

fn is_about(own: &RepoToRead, kept: &str, rule: &str) -> bool {
    let wanted = telling_words(rule);
    !wanted.is_empty()
        && (shares_a_word(&wanted, kept) || docs(own).any(|text| shares_a_word(&wanted, &text)))
}

fn docs(own: &RepoToRead) -> impl Iterator<Item = String> {
    let mut docs: Vec<&String> = own.files.iter().filter(|file| is_a_doc(file)).collect();
    docs.sort_by_key(|file| (file.matches('/').count(), *file));
    docs.into_iter().take(MOST_DOCS).filter_map(|file| {
        let path = own.folder.join(file);
        let about = fs::symlink_metadata(&path).ok()?;
        let is_small = about.is_file() && about.len() <= LARGEST_DOC;
        is_small.then(|| fs::read_to_string(path).ok())?
    })
}

fn is_a_doc(file: &str) -> bool {
    let extension = Path::new(file).extension();
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case(MARKDOWN))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROMPT: &str = "Add retry. A write must never go out twice.";

    struct Setup {
        folders: tempfile::TempDir,
    }

    impl Setup {
        fn with_doc(text: &str) -> Setup {
            let folders = tempfile::tempdir().unwrap();
            fs::create_dir_all(folders.path().join("api/docs")).unwrap();
            fs::write(folders.path().join("api/docs/queue.md"), text).unwrap();
            Setup { folders }
        }

        fn found(&self, prompt: &str) -> Option<String> {
            let api = RepoToRead {
                repo: repo(),
                folder: self.folders.path().join("api"),
                files: vec!["docs/queue.md".to_string(), "src/queue.ts".to_string()],
            };
            let found = rule_to_keep(&self.home(), prompt, &[api]).unwrap();
            found.map(|found| found.rule)
        }

        fn home(&self) -> PathBuf {
            self.folders.path().join("home")
        }
    }

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    #[test]
    fn a_rule_about_a_word_in_the_docs_is_found_until_you_keep_it() {
        let setup = Setup::with_doc("Each write goes to the queue.");
        let rule = "A write must never go out twice.";
        assert_eq!(setup.found(PROMPT).as_deref(), Some(rule));
        file::add(&setup.home(), &repo(), rule).unwrap();
        assert_eq!(setup.found(PROMPT), None);
        let next = "Only one write per second.";
        assert_eq!(setup.found(next).as_deref(), Some(next));
    }

    #[test]
    fn a_rule_about_nothing_the_repo_knows_isnt_found() {
        let setup = Setup::with_doc("You must never do this.");
        assert_eq!(setup.found(PROMPT), None);
        assert_eq!(setup.found("Add retry to the queue."), None);
    }

    #[test]
    fn tako_asks_once_per_task() {
        let offers = Offers::default();
        let session = SessionId("add-retry".to_string());
        let task = |name: &str| Some(TaskId(name.to_string()));
        assert!(offers.is_the_first_of(&session, task("task-1")));
        assert!(!offers.is_the_first_of(&session, task("task-1")));
        assert!(offers.is_the_first_of(&session, task("task-2")));
    }
}
