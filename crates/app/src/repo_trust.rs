use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tako_protocol::trust::RepoTrust;

#[derive(Debug, Default)]
pub struct TrustPrompts {
    reports: BTreeMap<PathBuf, RepoTrust>,
    not_now: BTreeSet<PathBuf>,
}

impl TrustPrompts {
    pub fn ask(&mut self, report: RepoTrust) {
        if !report.state.needs_an_answer() {
            self.forget(&report.folder);
            return;
        }
        self.not_now.remove(&report.folder);
        self.reports.insert(report.folder.clone(), report);
    }

    pub fn forget(&mut self, folder: &Path) {
        self.reports.remove(folder);
        self.not_now.remove(folder);
    }

    pub fn not_now(&mut self, folder: &Path) {
        if self.reports.contains_key(folder) {
            self.not_now.insert(folder.to_path_buf());
        }
    }

    pub fn review(&mut self, folder: &Path) {
        self.not_now.remove(folder);
    }

    pub fn digest(&self, folder: &Path) -> Option<String> {
        self.reports.get(folder).map(|report| report.digest.clone())
    }

    pub fn prompt_for(&self, folders: &[PathBuf]) -> Option<&RepoTrust> {
        self.first_of(folders, |folder| !self.not_now.contains(folder))
    }

    pub fn put_off_for(&self, folders: &[PathBuf]) -> Option<&RepoTrust> {
        self.first_of(folders, |folder| self.not_now.contains(folder))
    }

    fn first_of(&self, folders: &[PathBuf], wanted: impl Fn(&Path) -> bool) -> Option<&RepoTrust> {
        folders
            .iter()
            .filter(|folder| wanted(folder))
            .find_map(|folder| self.reports.get(folder))
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::trust::TrustState;

    use super::*;

    fn report(folder: &str, state: TrustState) -> RepoTrust {
        RepoTrust {
            folder: PathBuf::from(folder),
            repo: None,
            state,
            digest: "3f1c".to_string(),
            items: Vec::new(),
            changes: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn folders() -> Vec<PathBuf> {
        vec![PathBuf::from("/repos/api")]
    }

    #[test]
    fn an_untrusted_repo_gets_a_prompt() {
        let mut prompts = TrustPrompts::default();
        prompts.ask(report("/repos/api", TrustState::Untrusted));
        assert!(prompts.prompt_for(&folders()).is_some());
    }

    #[test]
    fn not_now_turns_the_prompt_into_a_banner_until_you_review() {
        let mut prompts = TrustPrompts::default();
        prompts.ask(report("/repos/api", TrustState::Changed));
        prompts.not_now(Path::new("/repos/api"));
        assert!(prompts.prompt_for(&folders()).is_none());
        assert!(prompts.put_off_for(&folders()).is_some());
        prompts.review(Path::new("/repos/api"));
        assert!(prompts.prompt_for(&folders()).is_some());
    }

    #[test]
    fn a_trusted_repo_drops_its_prompt() {
        let mut prompts = TrustPrompts::default();
        prompts.ask(report("/repos/api", TrustState::Untrusted));
        prompts.ask(report("/repos/api", TrustState::Trusted));
        assert!(prompts.prompt_for(&folders()).is_none());
        assert!(prompts.put_off_for(&folders()).is_none());
    }
}
