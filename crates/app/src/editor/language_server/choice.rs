use tako_protocol::language_server::{LanguageServerChoices, ProgramFile, RunIn};
use tako_protocol::trust::LineChange;

use super::labels::{self, About, Here};
use tako_protocol::repo_or_folder::RepoOrFolder;

const EVERY_ANSWER: [RunIn; 3] = [RunIn::Off, RunIn::YourFolder, RunIn::Everywhere];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub choices: LanguageServerChoices,
    pub here: Here,
    pub run_in: RunIn,
    pub repo_code: RunIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answers {
    pub run_in: RunIn,
    pub repo_code: RunIn,
}

impl Answers {
    pub const OFF: Answers = Answers {
        run_in: RunIn::Off,
        repo_code: RunIn::Off,
    };
}

impl Choice {
    pub fn new(choices: LanguageServerChoices, here: Here) -> Choice {
        if here == Here::ScratchFolder {
            return Choice::to_start_in_scratch_folders(choices);
        }
        let widest = widest(&choices);
        let run_in = choices.run_in.unwrap_or(widest).min(widest);
        Choice {
            run_in,
            repo_code: choices.repo_code.unwrap_or(RunIn::Off).min(run_in),
            choices,
            here,
        }
    }

    fn to_start_in_scratch_folders(choices: LanguageServerChoices) -> Choice {
        Choice {
            choices,
            here: Here::ScratchFolder,
            run_in: RunIn::YourFolder,
            repo_code: RunIn::Off,
        }
    }

    pub fn with_new_choices(&self, choices: LanguageServerChoices) -> Choice {
        let widest = widest(&choices);
        Choice {
            run_in: self.run_in.min(widest),
            repo_code: self.repo_code.min(widest),
            choices,
            here: self.here,
        }
    }

    pub fn own(&self) -> RepoOrFolder {
        RepoOrFolder::with(self.choices.has_repo)
    }

    pub fn answers_to_pick(&self) -> Vec<RunIn> {
        let widest = widest(&self.choices);
        EVERY_ANSWER
            .into_iter()
            .filter(|answer| *answer <= widest)
            .collect()
    }

    pub fn runs_an_arms_code(&self, about: About, answer: RunIn) -> bool {
        about == About::ItsOwnCode && answer != RunIn::Off && answer == widest(&self.choices)
    }

    pub fn answers(&self) -> Answers {
        Answers {
            run_in: self.run_in,
            repo_code: self.repo_code,
        }
    }

    pub fn pick(&mut self, answers: Answers) {
        self.pick_where_it_runs(answers.run_in);
        self.pick_the_repos_code(answers.repo_code);
    }

    pub fn pick_where_it_runs(&mut self, run_in: RunIn) {
        self.run_in = run_in.min(widest(&self.choices));
        self.repo_code = self.repo_code.min(self.run_in);
    }

    fn can_run_the_repos_code(&self, repo_code: RunIn) -> bool {
        repo_code <= self.run_in
    }

    pub fn why_you_cant_pick(&self, about: About, answer: RunIn) -> Option<String> {
        let can_pick = about == About::WhereItRuns || self.can_run_the_repos_code(answer);
        (!can_pick).then(|| labels::doesnt_run_in(self.choices.language, answer, self.own()))
    }

    pub fn pick_the_repos_code(&mut self, repo_code: RunIn) {
        if self.can_run_the_repos_code(repo_code) {
            self.repo_code = repo_code;
        }
    }

    fn covers_this_place(&self, run_in: RunIn) -> bool {
        match self.here {
            Here::YourFolder | Here::ScratchFolder | Here::ReposPage => run_in >= RunIn::YourFolder,
            Here::ArmsWorktree => run_in == RunIn::Everywhere,
        }
    }

    pub fn starts_here(&self) -> bool {
        self.here != Here::ReposPage && self.nothing_keeps_it_off()
    }

    pub fn nothing_keeps_it_off(&self) -> bool {
        let files = &self.choices.program_files;
        let can_accept_every_file = files.iter().all(|file| file.problem.is_none());
        let may_run_the_repos_code = self.choices.first_that_needs_repo_code().is_none()
            || self.covers_this_place(self.repo_code);
        self.covers_this_place(self.run_in) && can_accept_every_file && may_run_the_repos_code
    }

    pub fn why_it_stays_off(&self) -> Option<String> {
        if self.here == Here::ScratchFolder {
            let file = self.choices.first_that_needs_repo_code()?;
            return Some(labels::stays_off_in_this_scratch_folder(&file.path));
        }
        let names_a_known_program =
            |file: &&ProgramFile| file.repo_programs.iter().any(|program| program.is_known);
        let named = self
            .choices
            .program_files
            .iter()
            .find(names_a_known_program);
        let stays_off_here = self.repo_code == RunIn::Off && self.covers_this_place(self.run_in);
        let stays_off_in_worktrees =
            (self.run_in, self.repo_code) == (RunIn::Everywhere, RunIn::YourFolder);
        match named {
            Some(file) if stays_off_here => {
                Some(labels::stays_off_with_never(&file.path, self.own()))
            }
            Some(file) if stays_off_in_worktrees => {
                Some(labels::stays_off_in_worktrees(&file.path))
            }
            Some(_) => None,
            None => {
                let file = &self.choices.first_that_needs_repo_code()?.path;
                if stays_off_here {
                    Some(labels::can_run_code_with_never(file, self.own()))
                } else {
                    stays_off_in_worktrees.then(|| labels::can_run_code_in_worktrees(file))
                }
            }
        }
    }

    fn saved_answers(&self) -> Option<Answers> {
        self.choices.run_in?;
        Some(Choice::new(self.choices.clone(), self.here).answers())
    }

    pub fn why_not_saved_yet(&self) -> Option<String> {
        let saved = self.saved_answers();
        let is_saved = saved == Some(self.answers());
        (!is_saved).then(|| labels::answers_not_saved_yet(self.choices.language, saved.is_some()))
    }

    pub fn changed_files(&self) -> Vec<&ProgramFile> {
        let files = &self.choices.program_files;
        let had_an_answer = self
            .choices
            .run_in
            .is_some_and(|run_in| run_in != RunIn::Off)
            || files.iter().any(has_a_line_you_accepted);
        files
            .iter()
            .filter(|file| had_an_answer && is_changed(file))
            .collect()
    }

    pub fn only_change(&self) -> Option<&ProgramFile> {
        let files = &self.choices.program_files;
        let mut waiting = files
            .iter()
            .filter(|file| is_changed(file) || file.problem.is_some());
        let first = waiting.next()?;
        let is_the_only_one = waiting.next().is_none() && first.problem.is_none();
        is_the_only_one.then_some(first)
    }
}

fn widest(choices: &LanguageServerChoices) -> RunIn {
    if choices.has_repo {
        RunIn::Everywhere
    } else {
        RunIn::YourFolder
    }
}

fn is_changed(file: &ProgramFile) -> bool {
    file.diff.iter().any(|line| line.change != LineChange::Same)
}

fn has_a_line_you_accepted(file: &ProgramFile) -> bool {
    file.diff
        .iter()
        .any(|line| line.change != LineChange::Added)
}

pub fn is_new(file: &ProgramFile) -> bool {
    !has_a_line_you_accepted(file)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::language_server::{Language, RepoProgram};
    use tako_protocol::trust::DiffLine;

    use super::*;

    const CONFIG: &str = "native/.cargo/config.toml";

    fn lines(change: LineChange) -> Vec<DiffLine> {
        vec![DiffLine {
            change,
            text: "[build]".to_string(),
        }]
    }

    fn file(path: &str, change: LineChange, programs: &[(&str, bool)]) -> ProgramFile {
        ProgramFile {
            path: PathBuf::from(path),
            diff: lines(change),
            problem: None,
            repo_programs: programs
                .iter()
                .map(|(name, is_known)| RepoProgram {
                    name: name.to_string(),
                    is_known: *is_known,
                })
                .collect(),
        }
    }

    fn choice(here: Here, program_files: Vec<ProgramFile>) -> Choice {
        let choices = LanguageServerChoices {
            language: Language::Rust,
            has_repo: true,
            run_in: None,
            repo_code: None,
            digest: "one".to_string(),
            program_files,
        };
        Choice::new(choices, here)
    }

    fn with_a_repo_program(here: Here) -> Choice {
        let config = file(CONFIG, LineChange::Added, &[("tools/rustc.sh", true)]);
        choice(here, vec![config])
    }

    #[test]
    fn everywhere_and_never_are_picked_when_tako_asks() {
        let choice = choice(Here::YourFolder, Vec::new());
        assert_eq!(
            (choice.run_in, choice.repo_code),
            (RunIn::Everywhere, RunIn::Off)
        );
    }

    fn in_a_plain_folder(run_in: Option<RunIn>, repo_code: Option<RunIn>) -> Choice {
        let choices = LanguageServerChoices {
            has_repo: false,
            run_in,
            repo_code,
            ..choice(Here::YourFolder, Vec::new()).choices
        };
        Choice::new(choices, Here::YourFolder)
    }

    fn in_a_scratch_folder(run_in: Option<RunIn>, program_files: Vec<ProgramFile>) -> Choice {
        let choices = LanguageServerChoices {
            has_repo: false,
            run_in,
            repo_code: run_in,
            ..choice(Here::ScratchFolder, program_files).choices
        };
        Choice::new(choices, Here::ScratchFolder)
    }

    #[test]
    fn in_a_scratch_folder_start_never_runs_the_folders_code() {
        for saved in [None, Some(RunIn::Off), Some(RunIn::YourFolder)] {
            let choice = in_a_scratch_folder(saved, Vec::new());
            let start = Answers {
                run_in: RunIn::YourFolder,
                repo_code: RunIn::Off,
            };
            assert_eq!(choice.answers(), start);
            assert!(choice.starts_here());
            assert_eq!(choice.why_it_stays_off(), None);
        }
    }

    #[test]
    fn a_file_that_can_run_code_keeps_it_off_in_a_scratch_folder() {
        let why = |path, programs: &[(&str, bool)]| {
            let file = file(path, LineChange::Added, programs);
            let choice = in_a_scratch_folder(None, vec![file]);
            assert!(!choice.starts_here());
            choice.why_it_stays_off().unwrap()
        };
        assert_eq!(
            why(".cargo/config.toml", &[("sh -c", false)]),
            "It stays off here, because .cargo/config.toml can run the folder's own code."
        );
        assert_eq!(
            why("rust-analyzer.toml", &[]),
            "It stays off here, because rust-analyzer.toml can run the folder's own code."
        );
    }

    #[test]
    fn a_plain_folder_has_two_answers() {
        let mut choice = in_a_plain_folder(None, None);
        assert_eq!(choice.answers_to_pick(), [RunIn::Off, RunIn::YourFolder]);
        let picked = |choice: &Choice| (choice.run_in, choice.repo_code);
        assert_eq!(picked(&choice), (RunIn::YourFolder, RunIn::Off));
        assert!(choice.starts_here());
        choice.pick_where_it_runs(RunIn::Everywhere);
        choice.pick_the_repos_code(RunIn::Everywhere);
        assert_eq!(picked(&choice), (RunIn::YourFolder, RunIn::Off));
        let wide = Some(RunIn::Everywhere);
        let by_hand = in_a_plain_folder(wide, wide);
        assert_eq!(picked(&by_hand), (RunIn::YourFolder, RunIn::YourFolder));
    }

    #[test]
    fn the_widest_answer_runs_what_an_arm_wrote() {
        let plain = in_a_plain_folder(None, None);
        let in_a_repo = choice(Here::YourFolder, Vec::new());
        let is_risky =
            |choice: &Choice, answer| choice.runs_an_arms_code(About::ItsOwnCode, answer);
        assert!(is_risky(&plain, RunIn::YourFolder));
        assert!(!is_risky(&plain, RunIn::Off));
        assert!(!is_risky(&in_a_repo, RunIn::YourFolder));
        assert!(is_risky(&in_a_repo, RunIn::Everywhere));
        assert!(!plain.runs_an_arms_code(About::WhereItRuns, RunIn::YourFolder));
    }

    #[test]
    fn the_repos_code_never_runs_in_more_places_than_the_server() {
        let mut choice = choice(Here::YourFolder, Vec::new());
        choice.pick_the_repos_code(RunIn::Everywhere);
        choice.pick_where_it_runs(RunIn::YourFolder);
        assert_eq!(choice.repo_code, RunIn::YourFolder);
        choice.pick_the_repos_code(RunIn::Everywhere);
        assert_eq!(choice.repo_code, RunIn::YourFolder);
        choice.pick_where_it_runs(RunIn::Off);
        assert_eq!(choice.repo_code, RunIn::Off);
    }

    #[test]
    fn your_kept_answers_are_picked_but_never_one_you_cant_pick() {
        let kept = |run_in, repo_code| {
            let mut choice = choice(Here::YourFolder, Vec::new());
            choice.pick(Answers { run_in, repo_code });
            (choice.run_in, choice.repo_code)
        };
        let both = (RunIn::YourFolder, RunIn::YourFolder);
        assert_eq!(kept(both.0, both.1), both);
        assert_eq!(
            kept(RunIn::YourFolder, RunIn::Everywhere),
            (RunIn::YourFolder, RunIn::Off)
        );
    }

    #[test]
    fn unsaved_answers_name_your_saved_ones_only_when_you_have_them() {
        let mut choice = choice(Here::YourFolder, Vec::new());
        choice.pick_where_it_runs(RunIn::YourFolder);
        let ends_with = |choice: &Choice, end| choice.why_not_saved_yet().unwrap().ends_with(end);
        assert!(ends_with(&choice, "still off here."));
        choice.choices.run_in = Some(RunIn::Off);
        assert!(ends_with(&choice, "saved ones still count."));
    }

    #[test]
    fn answers_that_match_the_saved_ones_are_saved() {
        let mut choice = choice(Here::YourFolder, Vec::new());
        choice.pick_where_it_runs(RunIn::YourFolder);
        choice.choices.run_in = Some(RunIn::YourFolder);
        assert_eq!(choice.why_not_saved_yet(), None);
        choice.pick_the_repos_code(RunIn::YourFolder);
        assert!(choice.why_not_saved_yet().is_some());
    }

    #[test]
    fn an_answer_you_cant_pick_says_where_the_server_doesnt_run() {
        let mut choice = choice(Here::YourFolder, Vec::new());
        let whys = |choice: &Choice, about| {
            EVERY_ANSWER.map(|answer| choice.why_you_cant_pick(about, answer))
        };
        let in_your_folder = Some("rust-analyzer doesn't run in your folder.".to_string());
        let in_worktrees = Some("rust-analyzer doesn't run in worktrees.".to_string());
        assert_eq!(whys(&choice, About::ItsOwnCode), [None, None, None]);
        choice.pick_where_it_runs(RunIn::YourFolder);
        assert_eq!(
            whys(&choice, About::ItsOwnCode),
            [None, None, in_worktrees.clone()]
        );
        choice.pick_where_it_runs(RunIn::Off);
        assert_eq!(
            whys(&choice, About::ItsOwnCode),
            [None, in_your_folder, in_worktrees]
        );
        assert_eq!(whys(&choice, About::WhereItRuns), [None, None, None]);
    }

    #[test]
    fn a_server_starts_here_only_where_you_let_it() {
        let mut in_a_worktree = choice(Here::ArmsWorktree, Vec::new());
        assert!(in_a_worktree.starts_here());
        in_a_worktree.pick_where_it_runs(RunIn::YourFolder);
        assert!(!in_a_worktree.starts_here());
        let mut in_your_folder = choice(Here::YourFolder, Vec::new());
        in_your_folder.pick_where_it_runs(RunIn::YourFolder);
        assert!(in_your_folder.starts_here());
        in_your_folder.pick_where_it_runs(RunIn::Off);
        assert!(!in_your_folder.starts_here());
    }

    #[test]
    fn a_program_from_the_repo_keeps_it_off_until_you_allow_the_repos_code() {
        let mut choice = with_a_repo_program(Here::YourFolder);
        assert!(!choice.starts_here());
        let never = "With Never, it stays off here, because .cargo/config.toml runs a program from this repo.";
        assert_eq!(choice.why_it_stays_off().as_deref(), Some(never));
        choice.pick_the_repos_code(RunIn::YourFolder);
        assert!(choice.starts_here());
        let folder = "It starts in your folder. In worktrees it stays off, because .cargo/config.toml runs a program from this repo.";
        assert_eq!(choice.why_it_stays_off().as_deref(), Some(folder));
        choice.pick_the_repos_code(RunIn::Everywhere);
        assert_eq!(choice.why_it_stays_off(), None);
    }

    #[test]
    fn your_folder_isnt_enough_for_a_file_in_a_worktree() {
        let mut choice = with_a_repo_program(Here::ArmsWorktree);
        choice.pick_the_repos_code(RunIn::YourFolder);
        assert!(!choice.starts_here());
    }

    #[test]
    fn a_file_that_can_run_code_says_why_it_stays_off() {
        let unknown = file(CONFIG, LineChange::Added, &[("sh -c", false)]);
        let mut choice = choice(Here::YourFolder, vec![unknown]);
        assert!(!choice.starts_here());
        let never = "With Never, it stays off here, because .cargo/config.toml can run this repo's own code.";
        assert_eq!(choice.why_it_stays_off().as_deref(), Some(never));
        choice.pick_the_repos_code(RunIn::YourFolder);
        assert!(choice.starts_here());
        let folder = "It starts in your folder. In worktrees it stays off, because .cargo/config.toml can run this repo's own code.";
        assert_eq!(choice.why_it_stays_off().as_deref(), Some(folder));
        choice.pick_the_repos_code(RunIn::Everywhere);
        assert_eq!(choice.why_it_stays_off(), None);
    }

    #[test]
    fn rust_analyzers_own_file_says_why_it_stays_off() {
        let own_file = file("rust-analyzer.toml", LineChange::Added, &[]);
        let choice = choice(Here::YourFolder, vec![own_file]);
        let why = "With Never, it stays off here, because rust-analyzer.toml can run this repo's own code.";
        assert_eq!(choice.why_it_stays_off().as_deref(), Some(why));
    }

    #[test]
    fn a_file_tako_cant_show_keeps_it_off() {
        let broken = ProgramFile {
            problem: Some("It isn't text.".to_string()),
            ..file("rust-toolchain.toml", LineChange::Added, &[])
        };
        let choice = choice(Here::YourFolder, vec![broken]);
        assert!(!choice.starts_here());
        assert_eq!(choice.only_change(), None);
    }

    #[test]
    fn no_file_counts_as_changed_before_your_first_answer() {
        let new = file("rust-toolchain.toml", LineChange::Added, &[]);
        let accepted = file(CONFIG, LineChange::Same, &[]);
        let first = choice(Here::YourFolder, vec![new.clone(), new.clone()]);
        assert_eq!(first.changed_files(), Vec::<&ProgramFile>::new());
        let later = choice(Here::YourFolder, vec![new.clone(), accepted.clone()]);
        assert_eq!(later.changed_files(), [&new]);
        assert_eq!(later.only_change(), Some(&new));
        let both = choice(Here::YourFolder, vec![new.clone(), new, accepted]);
        assert_eq!(both.only_change(), None);
    }

    #[test]
    fn your_picks_stay_when_the_files_change() {
        let mut picked = with_a_repo_program(Here::YourFolder);
        picked.pick_the_repos_code(RunIn::YourFolder);
        let now = LanguageServerChoices {
            digest: "two".to_string(),
            ..picked.choices.clone()
        };
        let shown = picked.with_new_choices(now);
        assert_eq!(shown.repo_code, RunIn::YourFolder);
        assert_eq!(shown.choices.digest, "two");
    }
}
