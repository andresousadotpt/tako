use std::path::{Path, PathBuf};
use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::arm_file::ArmTool;

use super::output::Listing;
use super::tools::schema_object;
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;
use crate::git::history::{self, PastCommit};
use crate::rules::of_arm::ReadRules;

pub const HISTORY: &str = "history";

const ABOUT: &str = "Read the git history of a file or a folder in your repo: the people who changed it most, and its newest commits. Use it to find out why code is the way it is, and who to ask about it.";
const DEFAULT_COMMITS: usize = 20;
const MOST_PEOPLE: usize = 5;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryArgs {
    path: PathBuf,
    limit: Option<usize>,
    #[serde(default)]
    offset: usize,
}

#[derive(Debug, PartialEq, Eq)]
struct Person<'a> {
    name: &'a str,
    commits: usize,
    last: &'a str,
}

pub(super) struct Place {
    pub folder: PathBuf,
    pub path: String,
}

pub fn list(daemon: &Daemon, arm: &ArmId) -> Option<Tool> {
    cant_run_git(daemon, arm).then(tool)
}

fn cant_run_git(daemon: &Daemon, arm: &ArmId) -> bool {
    let limits = arm_record(daemon, arm).ok().and_then(|(_, own)| own.limits);
    limits.is_some_and(|limits| !limits.tools.contains(&ArmTool::Run))
}

fn tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "A file or a folder in your repo. Use . for the whole repo" },
            "limit": { "type": "integer", "minimum": 1, "description": "Most commits to list. Default 20" },
            "offset": { "type": "integer", "minimum": 0, "description": "Commits to skip. A list that was cut says which offset comes next. Default 0" }
        },
        "required": ["path"]
    });
    Tool::new(HISTORY, ABOUT, schema_object(schema))
}

pub async fn read(daemon: Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: HistoryArgs = serde_json::from_value(arguments)
        .map_err(|error| format!("The history arguments are wrong: {error}."))?;
    let git = daemon.git().await;
    let arm = arm.clone();
    let reading = tokio::task::spawn_blocking(move || {
        let folders = folders_of(&daemon, &arm)?;
        let place = place_of(&folders, &args.path)?;
        let asked = place.folder.join(&place.path);
        if let Some(why) = ReadRules::of(&daemon, &arm).why_not(&asked) {
            return Err(why);
        }
        let commits = history::of(&git, &place.folder, &place.path)
            .map_err(|_| format!("{} has no git history.", args.path.display()))?;
        let limit = args.limit.unwrap_or(DEFAULT_COMMITS);
        Ok(shown(&commits, limit, args.offset))
    });
    reading.await.map_err(|error| error.to_string())?
}

fn folders_of(daemon: &Daemon, arm: &ArmId) -> Result<Vec<PathBuf>, String> {
    let (file, record) = arm_record(daemon, arm).map_err(|error| error.message)?;
    let own = record.place.map(|place| place.folder().to_path_buf());
    Ok(own.into_iter().chain(file.folders).collect())
}

pub(super) fn place_of(folders: &[PathBuf], asked: &Path) -> Result<Place, String> {
    let refused = || format!("{} isn't in your repo.", asked.display());
    let real_folders: Vec<PathBuf> = folders
        .iter()
        .filter_map(|folder| folder.canonicalize().ok())
        .collect();
    let own = real_folders.first().ok_or_else(refused)?;
    let real = own.join(asked).canonicalize().map_err(|_| refused())?;
    let found = real_folders.iter().find_map(|folder| {
        let inside = real.strip_prefix(folder).ok()?.to_str()?;
        Some(Place {
            folder: folder.clone(),
            path: if inside.is_empty() { "." } else { inside }.to_string(),
        })
    });
    found.ok_or_else(refused)
}

fn shown(commits: &[PastCommit], limit: usize, offset: usize) -> String {
    if commits.is_empty() {
        return "No commit changed this path yet.".to_string();
    }
    let people: Vec<String> = who_changed_it(commits).iter().map(person_line).collect();
    let newest: Vec<String> = commits.iter().take(limit).map(commit_line).collect();
    let above = format!(
        "Who changed it most, in its last {}:\n{}\n\nNewest commits:\n",
        counted(commits.len()),
        people.join("\n"),
    );
    let listing = Listing {
        tool: HISTORY,
        above: &above,
        between: "\n",
        below: "",
    };
    listing.page(&newest, offset)
}

fn who_changed_it(commits: &[PastCommit]) -> Vec<Person<'_>> {
    let mut people: Vec<Person> = Vec::new();
    for commit in commits {
        match people.iter_mut().find(|own| own.name == commit.author) {
            Some(known) => known.commits += 1,
            None => people.push(Person {
                name: &commit.author,
                commits: 1,
                last: &commit.date,
            }),
        }
    }
    people.sort_by_key(|person| std::cmp::Reverse(person.commits));
    people.truncate(MOST_PEOPLE);
    people
}

fn person_line(person: &Person) -> String {
    let commits = counted(person.commits);
    format!("- {}: {commits}, the last on {}", person.name, person.last)
}

fn commit_line(commit: &PastCommit) -> String {
    let PastCommit {
        id,
        date,
        author,
        title,
    } = commit;
    format!("- {id} {date} {author}: {title}")
}

fn counted(commits: usize) -> String {
    match commits {
        1 => "1 commit".to_string(),
        many => format!("{many} commits"),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn commit(id: &str, date: &str, author: &str, title: &str) -> PastCommit {
        PastCommit {
            id: id.to_string(),
            date: date.to_string(),
            author: author.to_string(),
            title: title.to_string(),
        }
    }

    #[test]
    fn names_who_changed_a_path_most_and_its_newest_commits() {
        let commits = [
            commit("c3", "2026-12-20", "Sam", "Fix a typo"),
            commit("b2", "2026-11-02", "Kim", "Wait longer"),
            commit("a1", "2026-10-01", "Kim", "Add the retry"),
        ];
        assert_eq!(
            shown(&commits, 2, 0),
            "Who changed it most, in its last 3 commits:\n- Kim: 2 commits, the last on 2026-11-02\n- Sam: 1 commit, the last on 2026-12-20\n\nNewest commits:\n- c3 2026-12-20 Sam: Fix a typo\n- b2 2026-11-02 Kim: Wait longer"
        );
        assert_eq!(shown(&[], 2, 0), "No commit changed this path yet.");
    }

    #[test]
    fn a_path_counts_from_the_arms_own_folder_and_never_leaves_your_folders() {
        let own = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        fs::create_dir(own.path().join("src")).unwrap();
        fs::write(other.path().join("web.ts"), "").unwrap();
        let folders = [own.path().to_path_buf(), other.path().to_path_buf()];
        let found = |asked: &Path| place_of(&folders, asked).map(|place| place.path);

        assert_eq!(found(Path::new("src")).unwrap(), "src");
        assert_eq!(found(Path::new(".")).unwrap(), ".");
        assert_eq!(found(&other.path().join("web.ts")).unwrap(), "web.ts");
        let outside = tempfile::NamedTempFile::new().unwrap();
        for asked in [Path::new(".."), Path::new("src/../.."), outside.path()] {
            assert!(found(asked).is_err(), "{asked:?}");
        }
    }
}
