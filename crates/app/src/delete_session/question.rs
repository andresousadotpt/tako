use std::path::{Path, PathBuf};

use tako_protocol::session::{
    ConfirmedWorktree, GoneRepo, KeptBranch, ScratchFiles, SessionDeleteParams, SessionInfo,
    SubmoduleCommits, UncommittedChangesData, UncommittedWorktree,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::TerminalId;

use tako_terminal::visible;

use crate::labels::scratch;
use crate::parts::repo_badge::repo_name;

pub const DELETE_SESSION: &str = "Delete session";
pub const STOP_ITS_ARMS_FIRST: &str = "Stop its arms first";
pub const KEEP_SESSION: &str = "Keep session";
pub const CANCEL: &str = "Cancel";
pub const NOT_FOUND: &str = "not found";
const LOSE_CHANGES: &str = "Delete and lose changes";
const LOSE_FILES: &str = "Delete and lose files";
const LOSE_COMMITS: &str = "Delete and lose commits";
const LOSE_BOTH: &str = "Delete and lose both";
const DELETE_ANYWAY: &str = "Delete anyway";
const ONLY_IGNORED: &str = "Every change is committed. Only files git ignores would be lost.";
const ONLY_IGNORED_IN_THE_OTHER_REPOS: &str =
    "In the other repos, every change is committed. Only files git ignores would be lost.";
const IN_THE_OTHER_REPOS: &str = " in the other repos";
const BRANCHES_IN_THE_OTHER_REPOS: &str =
    "In the other repos, tako keeps a branch with commits that aren't merged, and tells you which.";
pub const IGNORED_TOO: &str = "Files git ignores, like .env, are deleted too.";
pub const YOUR_FOLDERS_STAY: &str = "Your own repo folders stay as they are.";
const PUSH_THEM: &str = "To keep them, push them from each submodule first.";
const PUSH_IT: &str = "To keep it, push it from the submodule first.";
const NOT_IN_A_KEPT_BRANCH: &str = "Commits in submodules aren't in it.";
const PUT_IT_BACK: &str = "If you moved it, put it back and try again.";
const BRANCHES: &str = "tako deletes the branches that are merged. It keeps a branch with commits that aren't, and tells you which.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub parts: Vec<Part>,
    pub detail: String,
    pub confirm: &'static str,
    pub confirms: Confirms,
    pub kind: QuestionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionKind {
    LoseWork,
    LoseScratchFiles,
    StopTerminals,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub why: String,
    pub rows: Vec<Row>,
    pub also: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub badge: String,
    pub path: String,
    pub more: Option<String>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Count(String),
    Folder(String),
    NotFound,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Confirms {
    pub discard: Vec<ConfirmedWorktree>,
    pub delete_anyway: Vec<PathBuf>,
    pub end_terminals: Vec<TerminalId>,
}

impl Confirms {
    pub fn add_to(self, params: &mut SessionDeleteParams) {
        params.discard.extend(self.discard);
        params.delete_anyway.extend(self.delete_anyway);
        params.end_terminals.extend(self.end_terminals);
    }
}

#[derive(Debug, Clone, Default)]
pub struct RepoFolders {
    repos: Vec<(RepoId, PathBuf)>,
    worktrees: Vec<(RepoId, PathBuf)>,
    scratch: Option<PathBuf>,
}

impl RepoFolders {
    pub fn of(info: &SessionInfo) -> RepoFolders {
        let repos = info
            .repos
            .iter()
            .map(|listed| (listed.repo.clone(), listed.folder.clone()));
        let worktrees = info
            .arms
            .iter()
            .filter_map(|arm| Some((arm.repo.clone(), arm.worktree.clone()?)));
        RepoFolders {
            repos: repos.collect(),
            worktrees: worktrees.collect(),
            scratch: info.scratch.clone(),
        }
    }

    pub fn badge_of_folder(&self, folder: &Path) -> String {
        self.worktrees
            .iter()
            .chain(&self.repos)
            .find(|(_, known)| folder.starts_with(known))
            .map_or_else(|| shown(folder), |(repo, _)| self.badge(repo))
    }

    pub fn badge(&self, repo: &RepoId) -> String {
        self.repos
            .iter()
            .find(|(listed, _)| listed == repo)
            .map_or_else(|| repo.0.clone(), |(_, folder)| shown(folder))
    }

    pub fn name(&self, repo: &RepoId) -> String {
        let badge = self.badge(repo);
        if self.is_scratch(Path::new(&badge)) {
            return scratch::THE_SCRATCH_FOLDER.to_string();
        }
        repo_name(&badge).to_string()
    }

    pub fn is_scratch(&self, folder: &Path) -> bool {
        self.scratch.as_deref() == Some(folder)
    }
}

pub fn title(session: &str) -> String {
    let question_mark = if session.ends_with('?') { "" } else { "?" };
    format!("Delete “{session}”{question_mark}")
}

pub fn questions(
    mut lost: UncommittedChangesData,
    folders: &RepoFolders,
    home: Option<&Path>,
) -> Vec<Question> {
    let scratch = lost.scratch.take().map(|files| about_scratch(&files));
    let work = about_work_and_gone(lost, folders, home);
    scratch.into_iter().chain(work).collect()
}

fn about_scratch(lost: &ScratchFiles) -> Question {
    let names: Vec<String> = lost.files.iter().map(|file| visible(file)).collect();
    let more = (lost.more_files > 0).then(|| format!(" and {} more", lost.more_files));
    Question {
        parts: vec![Part {
            why: scratch::has_files(count(&lost.files, lost.more_files)),
            rows: Vec::new(),
            also: Vec::new(),
        }],
        detail: names.join(", ") + &more.unwrap_or_default(),
        confirm: LOSE_FILES,
        confirms: Confirms {
            discard: vec![ConfirmedWorktree {
                worktree: lost.folder.clone(),
                revision: lost.revision,
            }],
            ..Confirms::default()
        },
        kind: QuestionKind::LoseScratchFiles,
    }
}

fn about_work_and_gone(
    lost: UncommittedChangesData,
    folders: &RepoFolders,
    home: Option<&Path>,
) -> Vec<Question> {
    let mut gone = lost.gone;
    if lost.worktrees.is_empty() {
        return gone.iter().map(|gone| about_gone(gone, home)).collect();
    }
    let work = Work::new(lost.worktrees, folders);
    let gone_beside_work = if work.submodules.is_empty() {
        gone.pop()
    } else {
        None
    };
    let last = match gone_beside_work {
        Some(last_gone) => about_both(&last_gone, &work, home),
        None => about_work(&work),
    };
    gone.iter()
        .map(|gone| about_gone(gone, home))
        .chain([last])
        .collect()
}

fn about_gone(gone: &GoneRepo, home: Option<&Path>) -> Question {
    let name = gone_name(gone);
    Question {
        parts: vec![gone_part(gone, &name, home)],
        detail: own_copy(&name),
        confirm: DELETE_ANYWAY,
        confirms: Confirms {
            delete_anyway: vec![gone.folder.clone()],
            ..Confirms::default()
        },
        kind: QuestionKind::LoseWork,
    }
}

fn about_both(gone: &GoneRepo, work: &Work, home: Option<&Path>) -> Question {
    let name = gone_name(gone);
    Question {
        parts: vec![gone_part(gone, &name, home), work.part_in_the_other_repos()],
        detail: format!("{} {BRANCHES_IN_THE_OTHER_REPOS}", own_copy(&name)),
        confirm: DELETE_ANYWAY,
        confirms: Confirms {
            discard: work.confirmed.clone(),
            delete_anyway: vec![gone.folder.clone()],
            ..Confirms::default()
        },
        kind: QuestionKind::LoseWork,
    }
}

fn about_work(work: &Work) -> Question {
    let has_changes = work.has_changes();
    let has_commits = !work.submodules.is_empty();
    let confirm = match (has_changes, has_commits) {
        (true, true) => LOSE_BOTH,
        (true, false) => LOSE_CHANGES,
        (false, true) => LOSE_COMMITS,
        (false, false) => LOSE_FILES,
    };
    let files = (has_changes || !has_commits).then(|| work.part());
    let commits = has_commits.then(|| work.commits_part());
    Question {
        parts: files.into_iter().chain(commits).collect(),
        detail: if has_commits {
            format!("{BRANCHES} {NOT_IN_A_KEPT_BRANCH}")
        } else {
            BRANCHES.to_string()
        },
        confirm,
        confirms: Confirms {
            discard: work.confirmed.clone(),
            ..Confirms::default()
        },
        kind: QuestionKind::LoseWork,
    }
}

fn gone_name(gone: &GoneRepo) -> String {
    repo_name(&shown(&gone.folder)).to_string()
}

fn own_copy(name: &str) -> String {
    format!(
        "The session has its own copy of {name}'s files. Delete anyway removes that copy, with any work in it that isn't committed."
    )
}

fn gone_part(gone: &GoneRepo, name: &str, home: Option<&Path>) -> Part {
    Part {
        why: format!("{name}'s folder is gone, so tako can't check its files or its branches."),
        rows: vec![Row {
            badge: shown(&gone.folder),
            path: with_tilde(&gone.folder, home),
            more: None,
            note: Some(Note::NotFound),
        }],
        also: vec![PUT_IT_BACK],
    }
}

struct Work {
    rows: Vec<Row>,
    not_committed: usize,
    submodules: Vec<Row>,
    submodule_commits: u32,
    confirmed: Vec<ConfirmedWorktree>,
}

impl Work {
    fn new(mut worktrees: Vec<UncommittedWorktree>, folders: &RepoFolders) -> Work {
        worktrees.sort_by_key(|work| (folders.name(&work.repo), work.worktree.clone()));
        let not_committed = worktrees
            .iter()
            .map(|work| count(&work.files, work.more_files))
            .sum();
        let rows = worktrees
            .iter()
            .filter_map(|work| {
                let badge = folders.badge(&work.repo);
                if not_committed > 0 {
                    row(badge, &work.files, work.more_files, Some(lines(work)))
                } else {
                    row(badge, &work.ignored, work.more_ignored, None)
                }
            })
            .collect();
        let submodules = worktrees
            .iter()
            .flat_map(|work| work.submodules.iter().map(|found| (&work.repo, found)));
        Work {
            submodules: submodules
                .clone()
                .map(|(repo, found)| submodule_row(folders.badge(repo), found))
                .collect(),
            submodule_commits: submodules.map(|(_, found)| found.commits).sum(),
            rows,
            not_committed,
            confirmed: worktrees.iter().map(confirmed).collect(),
        }
    }

    fn has_changes(&self) -> bool {
        self.not_committed > 0
    }

    fn part(&self) -> Part {
        if self.has_changes() {
            self.part_with(
                not_committed_line(self.not_committed, ""),
                Some(IGNORED_TOO),
            )
        } else {
            self.part_with(ONLY_IGNORED.to_string(), Some(YOUR_FOLDERS_STAY))
        }
    }

    fn part_in_the_other_repos(&self) -> Part {
        if self.has_changes() {
            let why = not_committed_line(self.not_committed, IN_THE_OTHER_REPOS);
            self.part_with(why, Some(IGNORED_TOO))
        } else {
            self.part_with(ONLY_IGNORED_IN_THE_OTHER_REPOS.to_string(), None)
        }
    }

    fn part_with(&self, why: String, also: Option<&'static str>) -> Part {
        Part {
            why,
            rows: self.rows.clone(),
            also: also.into_iter().collect(),
        }
    }

    fn commits_part(&self) -> Part {
        let (why, keep) = if self.submodule_commits == 1 {
            let why = "1 commit in a submodule isn't pushed. You lose it.";
            (why.to_string(), PUSH_IT)
        } else {
            let commits = self.submodule_commits;
            let why = format!("{commits} commits in submodules aren't pushed. You lose them.");
            (why, PUSH_THEM)
        };
        let ignored_too = (!self.has_changes()).then_some(IGNORED_TOO);
        Part {
            why,
            rows: self.submodules.clone(),
            also: [keep].into_iter().chain(ignored_too).collect(),
        }
    }
}

fn submodule_row(badge: String, submodule: &SubmoduleCommits) -> Row {
    let commits = submodule.commits;
    let unit = if commits == 1 { "commit" } else { "commits" };
    Row {
        badge,
        path: submodule.path.clone(),
        more: None,
        note: Some(Note::Count(format!("{commits} {unit}"))),
    }
}

fn confirmed(work: &UncommittedWorktree) -> ConfirmedWorktree {
    ConfirmedWorktree {
        worktree: work.worktree.clone(),
        revision: work.revision,
    }
}

fn not_committed_line(files: usize, place: &str) -> String {
    if files == 1 {
        format!("1 file{place} isn't committed. You lose its changes.")
    } else {
        format!("{files} files{place} aren't committed. You lose their changes.")
    }
}

fn lines(work: &UncommittedWorktree) -> Note {
    Note::Count(format!("+{} −{}", work.added, work.removed))
}

fn count(files: &[String], more: u32) -> usize {
    files.len() + more as usize
}

fn row(badge: String, files: &[String], more_files: u32, note: Option<Note>) -> Option<Row> {
    let path = files.first()?.clone();
    let more = count(files, more_files) - 1;
    Some(Row {
        badge,
        path,
        more: (more > 0).then(|| format!("and {more} more")),
        note,
    })
}

fn shown(folder: &Path) -> String {
    folder.display().to_string()
}

fn with_tilde(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(inside) => shown(&Path::new("~").join(inside)),
        None => shown(path),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptLine {
    pub before: String,
    pub branch: String,
    pub after: String,
}

pub fn kept_lines(session: &str, kept: &[KeptBranch], folders: &RepoFolders) -> Vec<KeptLine> {
    kept.iter()
        .enumerate()
        .map(|(index, kept)| KeptLine {
            before: if index == 0 {
                format!("Deleted “{session}”. Kept the branch")
            } else {
                "Kept the branch".to_string()
            },
            branch: kept.branch.clone(),
            after: format!(
                "in {}: {}",
                folders.name(&kept.repo),
                not_merged(kept.commits)
            ),
        })
        .collect()
}

fn not_merged(commits: u32) -> String {
    if commits == 1 {
        "1 commit isn't merged.".to_string()
    } else {
        format!("{commits} commits aren't merged.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders() -> RepoFolders {
        RepoFolders {
            repos: vec![
                (repo("sync-service"), PathBuf::from("/code/sync-service")),
                (RepoId("local/3f2a".to_string()), PathBuf::from("/code/api")),
            ],
            worktrees: vec![(repo("web"), PathBuf::from("/worktrees/web/writer-1"))],
            scratch: None,
        }
    }

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/acme/{name}"))
    }

    fn work(repo: RepoId, files: &[&str], ignored: &[&str]) -> UncommittedWorktree {
        let owned = |paths: &[&str]| paths.iter().map(|path| path.to_string()).collect();
        UncommittedWorktree {
            worktree: PathBuf::from("/worktrees").join(&repo.0),
            repo,
            revision: 7,
            files: owned(files),
            more_files: 0,
            added: 6,
            removed: 1,
            ignored: owned(ignored),
            more_ignored: 0,
            submodules: Vec::new(),
        }
    }

    fn with_commits(work: UncommittedWorktree, path: &str, commits: u32) -> UncommittedWorktree {
        let submodules = vec![SubmoduleCommits {
            path: path.to_string(),
            commits,
        }];
        UncommittedWorktree { submodules, ..work }
    }

    fn asked(worktrees: Vec<UncommittedWorktree>, gone: Vec<GoneRepo>) -> Vec<Question> {
        let lost = UncommittedChangesData {
            worktrees,
            gone,
            scratch: None,
        };
        questions(lost, &folders(), Some(Path::new("/Users/example")))
    }

    fn in_scratch(files: &[&str], more_files: u32) -> ScratchFiles {
        ScratchFiles {
            folder: PathBuf::from("/tako/scratch/learn"),
            revision: 9,
            files: files.iter().map(|file| file.to_string()).collect(),
            more_files,
        }
    }

    #[test]
    fn scratch_files_come_first_and_are_confirmed_by_their_folder() {
        let scratch = in_scratch(&["btree.rs", "notes.md"], 0);
        let lost = UncommittedChangesData {
            worktrees: vec![work(repo("web"), &["a.ts"], &[])],
            gone: Vec::new(),
            scratch: Some(scratch.clone()),
        };
        let asked = questions(lost, &folders(), None);
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0].kind, QuestionKind::LoseScratchFiles);
        assert_eq!(asked[0].detail, "btree.rs, notes.md");
        assert_eq!(asked[0].confirm, "Delete and lose files");
        let confirmed = &asked[0].confirms.discard[0];
        assert_eq!(confirmed.worktree, scratch.folder);
        assert_eq!(confirmed.revision, 9);
        assert_eq!(asked[1].kind, QuestionKind::LoseWork);
    }

    #[test]
    fn a_long_list_of_scratch_files_says_how_many_more() {
        let asked = about_scratch(&in_scratch(&["btree.rs", "notes.md"], 3));
        assert_eq!(asked.detail, "btree.rs, notes.md and 3 more");
        assert!(asked.parts[0].why.starts_with("Its 5 files are only"));
    }

    #[test]
    fn a_title_that_asks_gets_no_second_question_mark() {
        assert_eq!(title("Add retry"), "Delete “Add retry”?");
        assert_eq!(
            title("How do B-trees work?"),
            "Delete “How do B-trees work?”"
        );
    }

    #[test]
    fn changes_show_one_row_per_worktree_by_repo_name() {
        let mut long = work(repo("sync-service"), &["a.ts", "b.ts"], &[".env"]);
        long.more_files = 3;
        let local = work(RepoId("local/3f2a".to_string()), &["routes.ts"], &[]);
        let only_ignored = work(repo("web"), &[], &[".env"]);
        let [question] = asked(vec![long, only_ignored, local], Vec::new())
            .try_into()
            .unwrap();
        assert_eq!(
            question.parts[0].why,
            "6 files aren't committed. You lose their changes."
        );
        let rows: Vec<_> = question.parts[0]
            .rows
            .iter()
            .map(|row| (row.badge.as_str(), row.path.as_str(), row.more.as_deref()))
            .collect();
        assert_eq!(
            rows,
            [
                ("/code/api", "routes.ts", None),
                ("/code/sync-service", "a.ts", Some("and 4 more")),
            ]
        );
        assert_eq!(
            question.parts[0].rows[0].note,
            Some(Note::Count("+6 −1".to_string()))
        );
        assert_eq!(question.confirms.discard.len(), 3);
    }

    #[test]
    fn one_file_reads_as_one() {
        let one = asked(vec![work(repo("web"), &["a.ts"], &[])], Vec::new());
        assert_eq!(
            one[0].parts[0].why,
            "1 file isn't committed. You lose its changes."
        );
    }

    #[test]
    fn only_ignored_files_show_with_no_counts() {
        let ignored = vec![work(repo("web"), &[], &[".env", ".env.local"])];
        let [question] = asked(ignored, Vec::new()).try_into().unwrap();
        let part = &question.parts[0];
        assert_eq!(part.why, ONLY_IGNORED);
        assert_eq!(question.confirm, LOSE_FILES);
        assert_eq!(part.rows[0].more.as_deref(), Some("and 1 more"));
        assert_eq!(part.rows[0].note, None);
    }

    fn commit_rows(part: &Part) -> Vec<(&str, &str, Option<Note>)> {
        part.rows
            .iter()
            .map(|row| (row.badge.as_str(), row.path.as_str(), row.note.clone()))
            .collect()
    }

    fn count(text: &str) -> Option<Note> {
        Some(Note::Count(text.to_string()))
    }

    #[test]
    fn commits_in_submodules_ask_with_a_row_each() {
        let lost = vec![
            with_commits(work(repo("web"), &[], &[".env"]), "packages/icons", 1),
            with_commits(work(repo("sync-service"), &[], &[]), "vendor/proto", 2),
        ];
        let [question] = asked(lost, Vec::new()).try_into().unwrap();
        let [part] = &question.parts[..] else {
            panic!("not one part: {question:?}");
        };
        assert_eq!(
            part.why,
            "3 commits in submodules aren't pushed. You lose them."
        );
        assert_eq!(
            commit_rows(part),
            [
                ("/code/sync-service", "vendor/proto", count("2 commits")),
                ("github.com/acme/web", "packages/icons", count("1 commit")),
            ]
        );
        assert_eq!(part.also, [PUSH_THEM, IGNORED_TOO]);
        assert!(question.detail.ends_with(NOT_IN_A_KEPT_BRANCH));
        assert_eq!(question.confirm, LOSE_COMMITS);
        assert_eq!(question.confirms.discard.len(), 2);
    }

    #[test]
    fn one_commit_in_a_submodule_reads_as_one() {
        let lost = with_commits(work(repo("web"), &[], &[]), "packages/icons", 1);
        let [question] = asked(vec![lost], Vec::new()).try_into().unwrap();
        assert_eq!(
            question.parts[0].why,
            "1 commit in a submodule isn't pushed. You lose it."
        );
        assert_eq!(question.parts[0].also, [PUSH_IT, IGNORED_TOO]);
    }

    #[test]
    fn changes_and_commits_in_submodules_share_one_question() {
        let lost = vec![
            with_commits(work(repo("web"), &["a.ts"], &[]), "packages/icons", 1),
            with_commits(work(repo("sync-service"), &[], &[]), "vendor/proto", 2),
        ];
        let [question] = asked(lost, Vec::new()).try_into().unwrap();
        let [files, commits] = &question.parts[..] else {
            panic!("not two parts: {question:?}");
        };
        assert_eq!(files.rows.len(), 1);
        assert_eq!(files.also, [IGNORED_TOO]);
        assert_eq!(commits.rows.len(), 2);
        assert_eq!(commits.also, [PUSH_THEM]);
        assert_eq!(question.confirm, LOSE_BOTH);
        assert_eq!(question.confirms.discard.len(), 2);
    }

    #[test]
    fn a_gone_repo_and_commits_in_submodules_get_a_question_each() {
        for files in [&[][..], &["a.ts"][..]] {
            let lost = with_commits(work(repo("api"), files, &[]), "vendor/proto", 2);
            let [first, second] = asked(vec![lost], vec![gone("web")]).try_into().unwrap();
            assert_eq!(first.confirms.delete_anyway, [gone("web").folder]);
            assert!(first.confirms.discard.is_empty());
            assert_eq!(second.confirms.discard.len(), 1);
            assert!(second.confirms.delete_anyway.is_empty());
        }
    }

    fn gone(name: &str) -> GoneRepo {
        GoneRepo {
            repo: repo(name),
            folder: PathBuf::from("/Users/example/code").join(name),
        }
    }

    #[test]
    fn a_gone_repo_and_changes_share_one_question_and_one_confirm() {
        let changes = vec![
            work(repo("sync-service"), &["a.ts", "b.ts"], &[]),
            work(RepoId("local/3f2a".to_string()), &["routes.ts"], &[]),
        ];
        let [question] = asked(changes, vec![gone("web")]).try_into().unwrap();
        let whys: Vec<&str> = question
            .parts
            .iter()
            .map(|part| part.why.as_str())
            .collect();
        assert_eq!(
            whys,
            [
                "web's folder is gone, so tako can't check its files or its branches.",
                "3 files in the other repos aren't committed. You lose their changes.",
            ]
        );
        assert_eq!(question.parts[0].rows[0].path, "~/code/web");
        assert_eq!(question.parts[1].rows.len(), 2);
        assert_eq!(question.confirm, DELETE_ANYWAY);
        assert_eq!(question.confirms.discard.len(), 2);
        assert_eq!(question.confirms.delete_anyway, [gone("web").folder]);
    }

    #[test]
    fn a_gone_repo_and_only_ignored_files_share_one_question() {
        let ignored = vec![work(repo("api"), &[], &[".env", ".env.local"])];
        let [question] = asked(ignored, vec![gone("web")]).try_into().unwrap();
        let [first, second] = &question.parts[..] else {
            panic!("not two parts: {question:?}");
        };
        assert!(first.why.starts_with("web's folder is gone"));
        assert_eq!(first.also, [PUT_IT_BACK]);
        assert_eq!(second.why, ONLY_IGNORED_IN_THE_OTHER_REPOS);
        assert_eq!(second.rows[0].path, ".env");
        assert!(second.also.is_empty());
        assert!(question.detail.ends_with(BRANCHES_IN_THE_OTHER_REPOS));
        assert_eq!(question.confirm, DELETE_ANYWAY);
        assert_eq!(question.confirms.discard.len(), 1);
        assert_eq!(question.confirms.delete_anyway, [gone("web").folder]);
    }

    #[test]
    fn a_gone_repo_alone_says_what_tako_cant_check() {
        let [question] = asked(Vec::new(), vec![gone("web")]).try_into().unwrap();
        assert_eq!(
            question.parts[0].why,
            "web's folder is gone, so tako can't check its files or its branches."
        );
    }

    #[test]
    fn each_more_gone_repo_gets_its_own_question_first() {
        let all = asked(
            vec![work(repo("api"), &["a.ts"], &[])],
            vec![gone("web"), gone("infra")],
        );
        let parts: Vec<usize> = all.iter().map(|question| question.parts.len()).collect();
        assert_eq!(parts, [1, 2]);
        assert!(all[0].parts[0].why.starts_with("web's folder is gone"));
        assert!(all[1].parts[0].why.starts_with("infra's folder is gone"));
        assert_eq!(all[0].confirms.discard, []);
    }

    #[test]
    fn a_folder_has_the_badge_of_its_repo() {
        let badge = |folder: &str| folders().badge_of_folder(Path::new(folder));
        assert_eq!(badge("/code/sync-service/src"), "/code/sync-service");
        assert_eq!(badge("/worktrees/web/writer-1"), "github.com/acme/web");
        assert_eq!(badge("/code/notes"), "/code/notes");
    }

    #[test]
    fn a_folder_outside_your_home_shows_in_full() {
        let path = Path::new("/Volumes/code/web");
        assert_eq!(
            with_tilde(path, Some(Path::new("/Users/example"))),
            "/Volumes/code/web"
        );
        assert_eq!(with_tilde(path, None), "/Volumes/code/web");
    }

    #[test]
    fn the_notice_has_a_line_per_kept_branch() {
        let kept = |repo: RepoId, commits| KeptBranch {
            repo,
            branch: "tako/retry".to_string(),
            commits,
        };
        let kept = [
            kept(repo("sync-service"), 3),
            kept(RepoId("local/3f2a".to_string()), 1),
        ];
        let lines: Vec<String> = kept_lines("Add retry", &kept, &folders())
            .into_iter()
            .map(|line| format!("{} {} {}", line.before, line.branch, line.after))
            .collect();
        assert_eq!(
            lines,
            [
                "Deleted “Add retry”. Kept the branch tako/retry in sync-service: 3 commits aren't merged.",
                "Kept the branch tako/retry in api: 1 commit isn't merged.",
            ]
        );
    }
}
