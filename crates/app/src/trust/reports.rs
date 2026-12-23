use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::ArmId;
use tako_protocol::session::{ArmState, SessionArm, SessionInfo};
use tako_protocol::trust::{ArmConfig, RepoTrust, TrustItem, TrustPlace};

#[derive(Debug, Default)]
pub struct TrustReports {
    asked: BTreeMap<TrustPlace, Asked>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub report: Arc<RepoTrust>,
    pub changed_while_open: Option<Vec<String>>,
    is_put_off: bool,
    holds_the_cli: bool,
}

impl TrustReports {
    pub fn ask(&mut self, report: RepoTrust) {
        let holds_the_cli = self.holds_the_cli(&report.place());
        self.show(report, holds_the_cli);
    }

    pub fn ask_before_the_cli_opens(&mut self, report: RepoTrust) {
        self.show(report, true);
    }

    fn show(&mut self, report: RepoTrust, holds_the_cli: bool) {
        let place = report.place();
        if !report.state.needs_an_answer() {
            self.forget(&place);
            return;
        }
        let changed_while_open = self
            .open(&place)
            .and_then(|open| what_changed(open, &report));
        let asked = Asked {
            report: Arc::new(report),
            changed_while_open,
            is_put_off: false,
            holds_the_cli,
        };
        self.asked.insert(place, asked);
    }

    pub fn forget(&mut self, place: &TrustPlace) {
        self.asked.remove(place);
    }

    pub fn put_off(&mut self, place: &TrustPlace) {
        if let Some(asked) = self.asked.get_mut(place) {
            asked.is_put_off = true;
            asked.holds_the_cli = false;
            asked.changed_while_open = None;
        }
    }

    pub fn review(&mut self, place: &TrustPlace) {
        if let Some(asked) = self.asked.get_mut(place) {
            asked.is_put_off = false;
        }
    }

    pub fn digest(&self, place: &TrustPlace) -> Option<String> {
        self.asked
            .get(place)
            .map(|asked| asked.report.digest.clone())
    }

    pub fn has(&self, place: &TrustPlace) -> bool {
        self.asked.contains_key(place)
    }

    pub fn open(&self, place: &TrustPlace) -> Option<&Asked> {
        self.asked.get(place).filter(|asked| !asked.is_put_off)
    }

    pub fn is_put_off(&self, place: &TrustPlace) -> bool {
        self.asked.get(place).is_some_and(|asked| asked.is_put_off)
    }

    fn holds_the_cli(&self, place: &TrustPlace) -> bool {
        self.asked
            .get(place)
            .is_some_and(|asked| asked.holds_the_cli)
    }

    pub fn open_folder(&self, folders: &[PathBuf]) -> Option<&Asked> {
        folders
            .iter()
            .find_map(|folder| self.open(&TrustPlace::from(folder.as_path())))
    }

    pub fn folder_put_off(&self, folders: &[PathBuf]) -> Option<TrustPlace> {
        folders
            .iter()
            .map(|folder| TrustPlace::from(folder.as_path()))
            .find(|place| self.is_put_off(place))
    }

    pub fn waiting_arms(&self, info: &SessionInfo) -> Vec<ArmId> {
        info.arms
            .iter()
            .filter(|arm| needs_your_answer(arm) || self.holds_the_cli(&TrustPlace::from(&arm.arm)))
            .filter(|arm| self.open(&TrustPlace::from(&arm.arm)).is_some())
            .map(|arm| arm.arm.clone())
            .collect()
    }

    pub fn arms_put_off(&self, info: &SessionInfo) -> Vec<ArmId> {
        info.arms
            .iter()
            .filter(|arm| arm.state == ArmState::Running && needs_your_answer(arm))
            .filter(|arm| self.is_put_off(&TrustPlace::from(&arm.arm)))
            .map(|arm| arm.arm.clone())
            .collect()
    }

    pub fn follow_arms(&mut self, info: &SessionInfo) -> Vec<TrustPlace> {
        let mut missing = Vec::new();
        for arm in &info.arms {
            let place = TrustPlace::from(&arm.arm);
            if needs_your_answer(arm) {
                if !self.has(&place) {
                    missing.push(place);
                }
            } else if !self.holds_the_cli(&place) {
                self.forget(&place);
            }
        }
        missing
    }
}

pub fn needs_your_answer(arm: &SessionArm) -> bool {
    let may_start_again = matches!(arm.state, ArmState::Running | ArmState::Failed);
    may_start_again && arm.config == ArmConfig::Off
}

fn what_changed(open: &Asked, new: &RepoTrust) -> Option<Vec<String>> {
    if open.report.digest == new.digest {
        return open.changed_while_open.clone();
    }
    let hashes = |items: &[TrustItem]| -> BTreeSet<(PathBuf, String)> {
        items
            .iter()
            .map(|item| (item.path.clone(), item.hash.clone()))
            .collect()
    };
    let (before, after) = (hashes(&open.report.items), hashes(&new.items));
    let changed: BTreeSet<&PathBuf> = before
        .symmetric_difference(&after)
        .map(|(path, _)| path)
        .collect();
    Some(changed.into_iter().map(|path| file_name(path)).collect())
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use tako_protocol::trust::TrustState;

    use super::*;

    const API: &str = "/Users/example/repos/api";

    fn report(state: TrustState, digest: &str, files: &[(&str, &str)]) -> RepoTrust {
        RepoTrust {
            folder: PathBuf::from(API),
            arm: None,
            repo: None,
            state,
            digest: digest.to_string(),
            items: files
                .iter()
                .map(|(path, hash)| TrustItem {
                    path: PathBuf::from(path),
                    hash: hash.to_string(),
                    lines: Vec::new(),
                    line_count: 0,
                    warnings: Vec::new(),
                    agents: Vec::new(),
                })
                .collect(),
            changes: Vec::new(),
        }
    }

    fn untrusted(digest: &str, files: &[(&str, &str)]) -> RepoTrust {
        report(TrustState::Untrusted, digest, files)
    }

    fn folders() -> Vec<PathBuf> {
        vec![PathBuf::from(API)]
    }

    fn place() -> TrustPlace {
        TrustPlace::from(Path::new(API))
    }

    fn notice_after(first: RepoTrust, second: RepoTrust) -> Option<Vec<String>> {
        let mut reports = TrustReports::default();
        reports.ask(first);
        reports.ask(second);
        reports.open(&place()).unwrap().changed_while_open.clone()
    }

    #[test]
    fn an_untrusted_repo_gets_a_prompt() {
        let mut reports = TrustReports::default();
        reports.ask(untrusted("3f1c", &[]));
        assert!(reports.open_folder(&folders()).is_some());
    }

    #[test]
    fn not_now_closes_the_prompt_until_you_review() {
        let mut reports = TrustReports::default();
        reports.ask(report(TrustState::Changed, "3f1c", &[]));
        reports.put_off(&place());
        assert!(reports.open_folder(&folders()).is_none());
        assert_eq!(reports.folder_put_off(&folders()), Some(place()));
        reports.review(&place());
        assert!(reports.open_folder(&folders()).is_some());
    }

    #[test]
    fn a_trusted_repo_drops_its_prompt() {
        let mut reports = TrustReports::default();
        reports.ask(untrusted("3f1c", &[]));
        reports.ask(report(TrustState::Trusted, "3f1c", &[]));
        assert!(!reports.has(&place()));
    }

    #[test]
    fn a_first_prompt_has_no_notice() {
        let mut reports = TrustReports::default();
        reports.ask(untrusted("3f1c", &[]));
        assert_eq!(reports.open(&place()).unwrap().changed_while_open, None);
    }

    #[test]
    fn a_new_version_names_the_files_that_changed_came_and_went() {
        let first = [
            (".claude/hooks/format.sh", "9ab2"),
            (".claude/agents/reviewer.md", "77d1"),
            (".claude/settings.json", "b04e"),
        ];
        let second = [
            (".claude/hooks/format.sh", "c5d0"),
            (".mcp.json", "1e2f"),
            (".claude/settings.json", "b04e"),
        ];
        let notice = notice_after(untrusted("3f1c", &first), untrusted("8d02", &second));
        assert_eq!(notice.unwrap(), ["reviewer.md", "format.sh", ".mcp.json"]);
    }

    #[test]
    fn the_same_version_again_keeps_the_notice() {
        let files = [(".claude/hooks/format.sh", "9ab2")];
        let same = notice_after(untrusted("3f1c", &files), untrusted("3f1c", &files));
        assert_eq!(same, None);
    }

    #[test]
    fn a_change_after_not_now_asks_without_a_notice() {
        let mut reports = TrustReports::default();
        reports.ask(untrusted("3f1c", &[(".mcp.json", "9ab2")]));
        reports.put_off(&place());
        reports.ask(untrusted("8d02", &[(".mcp.json", "c5d0")]));
        assert_eq!(reports.open(&place()).unwrap().changed_while_open, None);
    }
}
