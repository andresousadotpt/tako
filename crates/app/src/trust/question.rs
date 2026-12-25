use std::collections::BTreeMap;
use std::path::PathBuf;

use tako_protocol::arm::ArmId;
use tako_protocol::trust::{
    ChangeKind, DiffLine, LineChange, RepoTrust, TrustChange, TrustItem, TrustPlace, TrustState,
};

use super::reports::{Asked, file_name};
use crate::labels;
use crate::labels::repo_or_folder::RepoOrFolder;

const CONFIG_STAYS_OFF: &str = "Not now keeps the config off. You can review it later.";

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub asked: Asked,
    pub arm: Option<ArmQuestion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmQuestion {
    pub arm: ArmId,
    pub agent: String,
    pub until_you_trust: UntilYouTrust,
    pub progress: Option<Progress>,
    pub next: Vec<ArmId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UntilYouTrust {
    WorksWithoutIt,
    DoesntStart,
    CliStaysClosed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub number: usize,
    pub total: usize,
}

pub struct Group {
    pub heading: String,
    pub files: Vec<File>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub note: Note,
    pub text: Text,
    pub line_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    Lines(usize),
    Counts { added: u32, removed: u32 },
    New,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Plain(Vec<DiffLine>),
    Diff(Vec<DiffLine>),
}

impl Question {
    pub fn report(&self) -> &RepoTrust {
        &self.asked.report
    }

    pub fn place(&self) -> TrustPlace {
        self.report().place()
    }

    pub fn starts_an_arm(&self) -> bool {
        self.arm
            .as_ref()
            .is_some_and(|arm| arm.until_you_trust == UntilYouTrust::DoesntStart)
    }

    pub fn title(&self) -> String {
        let word = RepoOrFolder::of(self.report().repo.as_ref()).word();
        match (&self.arm, self.report().state) {
            (Some(ArmQuestion { arm, .. }), _) => {
                format!("Trust the config in {arm}'s worktree?")
            }
            (None, TrustState::Changed) => format!("This {word}'s config changed"),
            (None, _) => format!("Trust this {word}'s config?"),
        }
    }

    pub fn progress(&self) -> Option<String> {
        let Progress { number, total } = self.arm.as_ref()?.progress?;
        Some(format!("{number} of {total}"))
    }

    pub fn body(&self) -> String {
        let name = file_name(&self.report().folder);
        match (&self.arm, self.report().state) {
            (Some(question), _) => question.body(),
            (None, TrustState::Changed) => format!(
                "tako turned off {name}'s config until you check the changes. The code still works."
            ),
            (None, _) => format!(
                "tako runs nothing from {name}'s config until you trust it. The code still works."
            ),
        }
    }

    pub fn reload_notice(&self) -> Option<String> {
        let changed = self.asked.changed_while_open.as_ref()?;
        let what = if changed.is_empty() {
            "The config".to_string()
        } else {
            labels::listed(changed)
        };
        Some(format!(
            "{what} changed while this was open. This is the new version, so check it again."
        ))
    }

    pub fn detail(&self) -> String {
        if let Some(question) = &self.arm {
            return question.detail();
        }
        match self.files_that_didnt_change() {
            0 => CONFIG_STAYS_OFF.to_string(),
            1 => format!("The other file didn't change. {CONFIG_STAYS_OFF}"),
            others => format!("The other {others} files didn't change. {CONFIG_STAYS_OFF}"),
        }
    }

    pub fn trust_label(&self) -> &'static str {
        if self.starts_an_arm() {
            labels::TRUST_AND_START
        } else {
            labels::TRUST
        }
    }

    pub fn groups(&self) -> Vec<Group> {
        let report = self.report();
        if report.changes.is_empty() {
            let items = report.items.iter();
            grouped(items.map(|item| (item.agents.as_slice(), File::from(item))))
        } else {
            let changes = report.changes.iter();
            grouped(changes.map(|change| (change.agents.as_slice(), File::from(change))))
        }
    }

    fn files_that_didnt_change(&self) -> usize {
        let report = self.report();
        if report.changes.is_empty() {
            return 0;
        }
        report
            .items
            .iter()
            .filter(|item| report.changes.iter().all(|change| change.path != item.path))
            .count()
    }
}

impl ArmQuestion {
    fn body(&self) -> String {
        let ArmQuestion { arm, agent, .. } = self;
        let until_then = match self.until_you_trust {
            UntilYouTrust::WorksWithoutIt => format!("{arm} works without it until you trust it."),
            UntilYouTrust::DoesntStart => {
                format!("{agent} can't skip it, so {arm} hasn't started.")
            }
            UntilYouTrust::CliStaysClosed => {
                format!("{arm}'s CLI doesn't open until you trust it.")
            }
        };
        format!("It isn't the config you trusted in the repo. {until_then}")
    }

    fn detail(&self) -> String {
        let arm = &self.arm;
        let next: Vec<String> = self.next.iter().map(ArmId::to_string).collect();
        let then = match next.as_slice() {
            [] => self.after_not_now(),
            [only] => format!("{only} is next."),
            several => format!("{} are next.", labels::listed(several)),
        };
        format!("Your answer counts only in {arm}'s worktree. {then}")
    }

    fn after_not_now(&self) -> String {
        match self.until_you_trust {
            UntilYouTrust::WorksWithoutIt => "Not now keeps the config off there.".to_string(),
            UntilYouTrust::DoesntStart => format!("Not now leaves {} stopped.", self.arm),
            UntilYouTrust::CliStaysClosed => "Not now keeps the CLI closed.".to_string(),
        }
    }
}

impl File {
    pub fn hidden_lines(&self) -> usize {
        self.line_count.saturating_sub(self.text.lines().len())
    }
}

impl Text {
    pub fn lines(&self) -> &[DiffLine] {
        match self {
            Text::Plain(lines) | Text::Diff(lines) => lines,
        }
    }

    pub fn has_marks(&self) -> bool {
        matches!(self, Text::Diff(_))
    }
}

impl From<&TrustItem> for File {
    fn from(item: &TrustItem) -> File {
        let line_count = item.line_count as usize;
        File {
            path: item.path.clone(),
            note: Note::Lines(line_count),
            text: Text::Plain(
                item.lines
                    .iter()
                    .map(|text| DiffLine {
                        change: LineChange::Same,
                        text: text.clone(),
                    })
                    .collect(),
            ),
            line_count,
            warnings: item.warnings.clone(),
        }
    }
}

impl From<&TrustChange> for File {
    fn from(change: &TrustChange) -> File {
        File {
            path: change.path.clone(),
            note: match change.kind {
                ChangeKind::New => Note::New,
                ChangeKind::Removed => Note::Removed,
                ChangeKind::Changed => Note::Counts {
                    added: change.added,
                    removed: change.removed,
                },
            },
            text: Text::Diff(change.lines.clone()),
            line_count: change.line_count as usize,
            warnings: change.warnings.clone(),
        }
    }
}

fn grouped<'a>(files: impl Iterator<Item = (&'a [String], File)>) -> Vec<Group> {
    let mut by_loader: BTreeMap<Option<&str>, Vec<File>> = BTreeMap::new();
    for (agents, file) in files {
        if agents.is_empty() {
            by_loader.entry(None).or_default().push(file);
            continue;
        }
        for agent in agents {
            let files = by_loader.entry(Some(agent)).or_default();
            files.push(file.clone());
        }
    }
    by_loader
        .into_iter()
        .map(|(agent, files)| Group {
            heading: agent.map_or_else(
                || labels::WHAT_TAKO_RUNS.to_string(),
                |agent| format!("What {agent} loads"),
            ),
            files,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use tako_protocol::storage::RepoId;

    use std::sync::Arc;

    use super::super::reports::TrustReports;
    use super::*;

    const CLAUDE_CODE: &str = "Claude Code";

    fn item(path: &str, agents: &[&str]) -> TrustItem {
        TrustItem {
            path: PathBuf::from(path),
            hash: "9ab2".to_string(),
            lines: vec!["#!/bin/sh".to_string()],
            line_count: 1,
            warnings: Vec::new(),
            agents: agents.iter().map(|agent| agent.to_string()).collect(),
        }
    }

    fn change(path: &str) -> TrustChange {
        TrustChange {
            path: PathBuf::from(path),
            kind: ChangeKind::Changed,
            lines: Vec::new(),
            line_count: 0,
            added: 1,
            removed: 1,
            warnings: Vec::new(),
            agents: vec![CLAUDE_CODE.to_string()],
        }
    }

    fn question(state: TrustState, items: Vec<TrustItem>, changes: Vec<TrustChange>) -> Question {
        let report = RepoTrust {
            folder: PathBuf::from("/Users/example/repos/api"),
            arm: None,
            repo: Some(RepoId("github.com/acme/api".to_string())),
            state,
            digest: "3f1c".to_string(),
            items,
            changes,
        };
        let place = report.place();
        let mut reports = TrustReports::default();
        reports.ask(report);
        Question {
            asked: reports.open(&place).unwrap().clone(),
            arm: None,
        }
    }

    fn arm_question(until_you_trust: UntilYouTrust, next: &[&str]) -> Question {
        let mut asked = question(TrustState::Changed, Vec::new(), Vec::new());
        let arm = ArmId("writer-1".to_string());
        Arc::make_mut(&mut asked.asked.report).arm = Some(arm.clone());
        Question {
            arm: Some(ArmQuestion {
                arm,
                agent: "Acme Agent".to_string(),
                until_you_trust,
                progress: None,
                next: next.iter().map(|name| ArmId(name.to_string())).collect(),
            }),
            ..asked
        }
    }

    #[test]
    fn a_new_repo_asks_to_trust_its_config() {
        let untrusted = question(TrustState::Untrusted, Vec::new(), Vec::new());
        assert_eq!(untrusted.title(), "Trust this repo's config?");
        assert_eq!(
            untrusted.body(),
            "tako runs nothing from api's config until you trust it. The code still works."
        );
        assert_eq!(untrusted.detail(), CONFIG_STAYS_OFF);
        assert_eq!(untrusted.trust_label(), "Trust");
    }

    #[test]
    fn a_changed_repo_says_its_config_is_off() {
        let changed = question(TrustState::Changed, Vec::new(), Vec::new());
        assert_eq!(changed.title(), "This repo's config changed");
        assert_eq!(
            changed.body(),
            "tako turned off api's config until you check the changes. The code still works."
        );
    }

    #[test]
    fn a_folder_with_no_repo_isnt_called_a_repo() {
        let title = |state| {
            let mut asked = question(state, Vec::new(), Vec::new());
            let folder = RepoId("folder/9f2c".to_string());
            Arc::make_mut(&mut asked.asked.report).repo = Some(folder);
            asked.title()
        };
        assert_eq!(title(TrustState::Untrusted), "Trust this folder's config?");
        assert_eq!(title(TrustState::Changed), "This folder's config changed");
    }

    #[test]
    fn a_changed_repo_shows_only_the_changes_and_counts_the_rest() {
        let hook = ".claude/hooks/format.sh";
        let items = vec![item(hook, &[CLAUDE_CODE]), item(".agents/mcp.json", &[])];
        let one = question(TrustState::Changed, items.clone(), vec![change(hook)]);
        let paths: Vec<PathBuf> = one
            .groups()
            .into_iter()
            .flat_map(|group| group.files)
            .map(|file| file.path)
            .collect();
        assert_eq!(paths, [PathBuf::from(hook)]);
        assert_eq!(
            one.detail(),
            format!("The other file didn't change. {CONFIG_STAYS_OFF}")
        );
        let more = [items, vec![item(".mcp.json", &[CLAUDE_CODE])]].concat();
        let two = question(TrustState::Changed, more, vec![change(hook)]);
        assert!(
            two.detail()
                .starts_with("The other 2 files didn't change. ")
        );
    }

    #[test]
    fn groups_files_by_who_loads_them_with_tako_first() {
        let asked = question(
            TrustState::Untrusted,
            vec![
                item(".claude/settings.json", &[CLAUDE_CODE]),
                item(".agents/mcp.json", &[]),
                item(".mcp.json", &[CLAUDE_CODE, "OpenCode"]),
            ],
            Vec::new(),
        );
        let found: Vec<(String, Vec<PathBuf>)> = asked
            .groups()
            .into_iter()
            .map(|group| {
                let paths = group.files.into_iter().map(|file| file.path).collect();
                (group.heading, paths)
            })
            .collect();
        let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                ("What tako runs".to_string(), paths(&[".agents/mcp.json"])),
                (
                    "What Claude Code loads".to_string(),
                    paths(&[".claude/settings.json", ".mcp.json"])
                ),
                ("What OpenCode loads".to_string(), paths(&[".mcp.json"])),
            ]
        );
    }

    #[test]
    fn an_arm_that_works_says_it_works_without_the_config() {
        let asked = arm_question(UntilYouTrust::WorksWithoutIt, &[]);
        assert_eq!(asked.title(), "Trust the config in writer-1's worktree?");
        assert_eq!(
            asked.body(),
            "It isn't the config you trusted in the repo. writer-1 works without it until you trust it."
        );
        assert_eq!(
            asked.detail(),
            "Your answer counts only in writer-1's worktree. Not now keeps the config off there."
        );
    }

    #[test]
    fn an_arm_that_cant_skip_the_config_starts_after_trust() {
        let asked = arm_question(UntilYouTrust::DoesntStart, &[]);
        assert_eq!(
            asked.body(),
            "It isn't the config you trusted in the repo. Acme Agent can't skip it, so writer-1 hasn't started."
        );
        assert_eq!(
            asked.detail(),
            "Your answer counts only in writer-1's worktree. Not now leaves writer-1 stopped."
        );
        assert_eq!(asked.trust_label(), "Trust and start");
    }

    #[test]
    fn an_arm_that_keeps_its_config_says_its_cli_stays_closed() {
        let asked = arm_question(UntilYouTrust::CliStaysClosed, &[]);
        assert_eq!(
            asked.body(),
            "It isn't the config you trusted in the repo. writer-1's CLI doesn't open until you trust it."
        );
        assert_eq!(
            asked.detail(),
            "Your answer counts only in writer-1's worktree. Not now keeps the CLI closed."
        );
        assert_eq!(asked.trust_label(), "Trust");
    }

    #[test]
    fn the_detail_names_the_arms_that_wait_next() {
        let detail = |next: &[&str]| arm_question(UntilYouTrust::WorksWithoutIt, next).detail();
        let answer = "Your answer counts only in writer-1's worktree.";
        assert_eq!(detail(&["tester-1"]), format!("{answer} tester-1 is next."));
        assert_eq!(
            detail(&["tester-1", "reviewer-1"]),
            format!("{answer} tester-1 and reviewer-1 are next.")
        );
    }

    #[test]
    fn a_reloaded_prompt_names_what_changed() {
        let mut asked = question(TrustState::Changed, Vec::new(), Vec::new());
        assert_eq!(asked.reload_notice(), None);
        asked.asked.changed_while_open = Some(vec!["format.sh".to_string()]);
        assert_eq!(
            asked.reload_notice().unwrap(),
            "format.sh changed while this was open. This is the new version, so check it again."
        );
    }

    #[test]
    fn a_long_file_says_how_many_lines_it_hides() {
        let long = TrustItem {
            lines: vec![String::new(); 10],
            line_count: 412,
            ..item(".claude/hooks/check-format.sh", &[CLAUDE_CODE])
        };
        assert_eq!(File::from(&long).hidden_lines(), 402);
        assert_eq!(File::from(&item(".mcp.json", &[])).hidden_lines(), 0);
    }
}
