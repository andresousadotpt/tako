use std::path::{Path, PathBuf};

use tako_protocol::session::{
    ConfirmedWorktree, GoneRepo, KeptBranch, SessionDeleteParams, SessionInfo,
    UncommittedChangesData, UncommittedWorktree,
};
use tako_protocol::storage::RepoId;

use crate::parts::repo_badge::repo_name;

pub const DELETE_SESSION: &str = "Delete session";
pub const STOP_ITS_ARMS_FIRST: &str = "Stop its arms first";
pub const KEEP_SESSION: &str = "Keep session";
pub const NOT_FOUND: &str = "not found";
const LOSE_CHANGES: &str = "Delete and lose changes";
const LOSE_FILES: &str = "Delete and lose files";
const DELETE_ANYWAY: &str = "Delete anyway";
const ONLY_IGNORED: &str = "Every change is committed. Only files git ignores would be lost.";
const IN_THE_OTHER_REPOS: &str = " in the other repos";
const BRANCHES_IN_THE_OTHER_REPOS: &str =
    "In the other repos, tako keeps a branch with commits that aren't merged, and tells you which.";
const IGNORED_TOO: &str = "Files git ignores, like .env, are deleted too.";
const YOUR_FOLDERS_STAY: &str = "Your own repo folders stay as they are.";
const PUT_IT_BACK: &str = "If you moved it, put it back and try again.";
const BRANCHES: &str = "tako deletes the branches that are merged. It keeps a branch with commits that aren't, and tells you which.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub parts: Vec<Part>,
    pub detail: String,
    pub confirm: &'static str,
    pub confirms: Confirms,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub why: String,
    pub rows: Vec<Row>,
    pub also: &'static str,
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
    Lines(String),
    NotFound,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Confirms {
    pub discard: Vec<ConfirmedWorktree>,
    pub delete_anyway: Vec<PathBuf>,
}

impl Confirms {
    pub fn add_to(self, params: &mut SessionDeleteParams) {
        params.discard.extend(self.discard);
        params.delete_anyway.extend(self.delete_anyway);
    }
}

#[derive(Debug, Clone, Default)]
pub struct RepoFolders(Vec<(RepoId, PathBuf)>);

impl RepoFolders {
    pub fn of(info: &SessionInfo) -> RepoFolders {
        let folders = info
            .repos
            .iter()
            .map(|listed| (listed.repo.clone(), listed.folder.clone()));
        RepoFolders(folders.collect())
    }

    fn badge(&self, repo: &RepoId) -> String {
        self.0
            .iter()
            .find(|(listed, _)| listed == repo)
            .map_or_else(|| repo.0.clone(), |(_, folder)| shown(folder))
    }

    fn name(&self, repo: &RepoId) -> String {
        repo_name(&self.badge(repo)).to_string()
    }
}

pub fn title(session: &str) -> String {
    format!("Delete “{session}”?")
}

pub fn questions(
    lost: UncommittedChangesData,
    folders: &RepoFolders,
    home: Option<&Path>,
) -> Vec<Question> {
    let mut gone = lost.gone;
    if lost.worktrees.is_empty() {
        return gone.iter().map(|gone| about_gone(gone, home)).collect();
    }
    let work = Work::new(lost.worktrees, folders);
    let gone_beside_changes = if work.not_committed > 0 {
        gone.pop()
    } else {
        None
    };
    let last = match gone_beside_changes {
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
        parts: vec![gone_part(
            gone,
            format!("{name}'s folder is gone, so tako can't check for unsaved work."),
            home,
        )],
        detail: own_copy(&name),
        confirm: DELETE_ANYWAY,
        confirms: Confirms {
            discard: Vec::new(),
            delete_anyway: vec![gone.folder.clone()],
        },
    }
}

fn about_both(gone: &GoneRepo, work: &Work, home: Option<&Path>) -> Question {
    let name = gone_name(gone);
    Question {
        parts: vec![
            gone_part(
                gone,
                format!("{name}'s folder is gone, so tako can't check its files or its branches."),
                home,
            ),
            work.part(not_committed_line(work.not_committed, IN_THE_OTHER_REPOS)),
        ],
        detail: format!("{} {BRANCHES_IN_THE_OTHER_REPOS}", own_copy(&name)),
        confirm: DELETE_ANYWAY,
        confirms: Confirms {
            discard: work.confirmed.clone(),
            delete_anyway: vec![gone.folder.clone()],
        },
    }
}

fn about_work(work: &Work) -> Question {
    let (why, confirm) = if work.not_committed > 0 {
        (not_committed_line(work.not_committed, ""), LOSE_CHANGES)
    } else {
        (ONLY_IGNORED.to_string(), LOSE_FILES)
    };
    Question {
        parts: vec![work.part(why)],
        detail: BRANCHES.to_string(),
        confirm,
        confirms: Confirms {
            discard: work.confirmed.clone(),
            delete_anyway: Vec::new(),
        },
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

fn gone_part(gone: &GoneRepo, why: String, home: Option<&Path>) -> Part {
    Part {
        why,
        rows: vec![Row {
            badge: shown(&gone.folder),
            path: with_tilde(&gone.folder, home),
            more: None,
            note: Some(Note::NotFound),
        }],
        also: PUT_IT_BACK,
    }
}

struct Work {
    rows: Vec<Row>,
    not_committed: usize,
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
        Work {
            rows,
            not_committed,
            confirmed: worktrees.iter().map(confirmed).collect(),
        }
    }

    fn part(&self, why: String) -> Part {
        Part {
            why,
            rows: self.rows.clone(),
            also: if self.not_committed > 0 {
                IGNORED_TOO
            } else {
                YOUR_FOLDERS_STAY
            },
        }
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
    Note::Lines(format!("+{} −{}", work.added, work.removed))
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
        RepoFolders(vec![
            (repo("sync-service"), PathBuf::from("/code/sync-service")),
            (RepoId("local/3f2a".to_string()), PathBuf::from("/code/api")),
        ])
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
        }
    }

    fn asked(worktrees: Vec<UncommittedWorktree>, gone: Vec<GoneRepo>) -> Vec<Question> {
        let lost = UncommittedChangesData { worktrees, gone };
        questions(lost, &folders(), Some(Path::new("/Users/example")))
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
            Some(Note::Lines("+6 −1".to_string()))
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
    fn a_gone_repo_and_only_ignored_files_get_a_question_each() {
        let ignored = vec![work(repo("api"), &[], &[".env", ".env.local"])];
        let [first, second] = asked(ignored, vec![gone("web")]).try_into().unwrap();
        assert!(first.parts[0].why.starts_with("web's folder is gone"));
        assert_eq!(first.confirms.discard, []);
        assert_eq!(first.confirms.delete_anyway, [gone("web").folder]);
        assert_eq!(second.parts[0].why, ONLY_IGNORED);
        assert_eq!(second.parts[0].rows[0].path, ".env");
        assert_eq!(second.confirms.discard.len(), 1);
        assert!(second.confirms.delete_anyway.is_empty());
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
