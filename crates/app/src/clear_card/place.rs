use std::path::{Component, Path, PathBuf};

use gpui::{App, AppContext, Entity, Task};
use tako_protocol::storage::ListedRepo;
use tako_protocol::story::{DiffStory, StoryEntry};
use tako_protocol::types::{SessionId, SessionSummary};

use crate::connection::Connection;
use crate::progress_page::ToClear;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodePlace {
    Change {
        session: SessionId,
        worktree: PathBuf,
    },
    File {
        session: SessionId,
        path: PathBuf,
    },
    Folder(PathBuf),
    Gone,
}

pub fn find(connection: &Entity<Connection>, what: &ToClear, cx: &mut App) -> Task<CodePlace> {
    if !stays_in_its_folder(&what.path) {
        return Task::ready(CodePlace::Gone);
    }
    let what = what.clone();
    let sessions = connection.read(cx).sessions().to_vec();
    let folders = folders_of(&what, connection.read(cx).repos());
    let own = what.session.clone();
    let own = own.filter(|own| sessions.iter().any(|listed| listed.session == *own));
    let story = own.map(|own| {
        let story = connection.update(cx, |connection, cx| connection.diff_story(own.clone(), cx));
        (own, story)
    });
    cx.spawn(async move |cx| {
        if let Some((session, story)) = story
            && let Some(worktree) = story
                .await
                .ok()
                .and_then(|story| worktree_of(&what, &story))
        {
            return CodePlace::Change { session, worktree };
        }
        let looking = async move { on_disk(&what, &sessions, &folders, Path::is_file) };
        cx.background_spawn(looking).await
    })
}

fn stays_in_its_folder(path: &str) -> bool {
    let mut parts = Path::new(path).components().peekable();
    parts.peek().is_some() && parts.all(|part| matches!(part, Component::Normal(_)))
}

fn folders_of(what: &ToClear, repos: &[ListedRepo]) -> Vec<PathBuf> {
    let same_repo = repos.iter().filter(|listed| listed.repo == what.repo);
    same_repo
        .flat_map(|listed| listed.folders.clone())
        .collect()
}

fn worktree_of(what: &ToClear, story: &DiffStory) -> Option<PathBuf> {
    let has_it = |entry: &&StoryEntry| entry.repo == what.repo && entry.paths.contains(&what.path);
    let mut entries = story.main.iter().chain(&story.side_effects);
    entries.find(has_it).map(|entry| entry.worktree.clone())
}

fn on_disk(
    what: &ToClear,
    sessions: &[SessionSummary],
    folders: &[PathBuf],
    is_file: impl Fn(&Path) -> bool,
) -> CodePlace {
    let has_it = |folder: &&PathBuf| is_file(&folder.join(&what.path));
    let is_its_own = |listed: &&SessionSummary| what.session.as_ref() == Some(&listed.session);
    let own = sessions.iter().filter(is_its_own);
    for listed in own.chain(sessions) {
        let mut same_repo = listed
            .your_folders()
            .filter(|folder| folders.contains(folder));
        if let Some(folder) = same_repo.find(has_it) {
            return CodePlace::File {
                session: listed.session.clone(),
                path: folder.join(&what.path),
            };
        }
    }
    match folders.iter().find(has_it) {
        Some(folder) => CodePlace::Folder(folder.clone()),
        None => CodePlace::Gone,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::storage::RepoId;

    use super::*;

    const API: &str = "/Users/example/repos/api";
    const COPY: &str = "/Users/example/copies/api";

    fn session(name: &str, folder: &str) -> SessionSummary {
        let summary = json!({
            "session": name, "title": {"text": name, "is_yours": false}, "folders": [folder],
            "state": "done", "waits_for": null, "pull_requests_ended": null,
        });
        serde_json::from_value(summary).unwrap()
    }

    fn cache_of(session: &str) -> ToClear {
        ToClear {
            repo: RepoId("github.com/acme/api".to_string()),
            path: "src/cache.ts".to_string(),
            session: Some(SessionId(session.to_string())),
            skip: None,
        }
    }

    fn file_in(session: &str, folder: &str) -> CodePlace {
        CodePlace::File {
            session: SessionId(session.to_string()),
            path: Path::new(folder).join("src/cache.ts"),
        }
    }

    fn look(what: &ToClear, sessions: &[SessionSummary], on_disk_in: &[&str]) -> CodePlace {
        let folders = [PathBuf::from(API), PathBuf::from(COPY)];
        on_disk(what, sessions, &folders, |path| {
            on_disk_in.iter().any(|folder| path.starts_with(folder))
        })
    }

    #[test]
    fn its_own_session_comes_before_the_newest_one() {
        let sessions = [session("newest", API), session("own", COPY)];
        let both = [API, COPY];
        let found = look(&cache_of("own"), &sessions, &both);
        assert_eq!(found, file_in("own", COPY));
        let found = look(&cache_of("deleted"), &sessions, &both);
        assert_eq!(found, file_in("newest", API));
        let found = look(&cache_of("own"), &sessions, &[API]);
        assert_eq!(found, file_in("newest", API));
    }

    #[test]
    fn with_no_session_its_a_folder_and_with_no_file_its_gone() {
        let other = [session("web", "/Users/example/repos/web")];
        let found = look(&cache_of("deleted"), &other, &[COPY]);
        assert_eq!(found, CodePlace::Folder(PathBuf::from(COPY)));
        assert_eq!(look(&cache_of("deleted"), &other, &[]), CodePlace::Gone);
    }

    #[test]
    fn a_path_never_leaves_its_folder() {
        for path in ["../secrets.ts", "/etc/hosts", "src/../../up.ts", ""] {
            assert!(!stays_in_its_folder(path), "{path}");
        }
        assert!(stays_in_its_folder("src/cache.ts"));
    }
}
