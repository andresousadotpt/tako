use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tako_protocol::learner::{CountedLines, LearnerChanged};
use tako_protocol::method;
use tako_protocol::storage::RepoId;

use super::follow_git::NewCommit;
use super::lines::Lines;
use super::locked;
use crate::daemon::Daemon;
use crate::error::without_code;
use crate::repo_methods;

const FRESH_FOR: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Counter {
    kept: Mutex<HashMap<RepoId, Kept>>,
    one_at_a_time: tokio::sync::Mutex<()>,
}

#[derive(Default)]
struct Kept {
    lines: Option<Arc<Lines>>,
    why_not: Option<String>,
    is_counting: bool,
    walked_at: Option<Instant>,
}

struct Count {
    lines: Lines,
    why_not: Option<String>,
}

impl Counter {
    fn kept(&self) -> MutexGuard<'_, HashMap<RepoId, Kept>> {
        locked(&self.kept)
    }

    fn may_start(&self, repo: &RepoId) -> bool {
        let mut kept = self.kept();
        let own = kept.entry(repo.clone()).or_default();
        let is_fresh = own.walked_at.is_some_and(|at| at.elapsed() < FRESH_FOR);
        if own.is_counting || is_fresh {
            return false;
        }
        own.is_counting = true;
        true
    }

    fn before(&self, repo: &RepoId) -> Option<Arc<Lines>> {
        self.kept().get(repo)?.lines.clone()
    }

    fn done(&self, repo: &RepoId, count: Option<Count>) -> bool {
        let mut kept = self.kept();
        let own = kept.entry(repo.clone()).or_default();
        own.is_counting = false;
        let Some(count) = count else {
            return false;
        };
        own.walked_at = repo.is_a_folder().then(Instant::now);
        let is_new = own.lines.as_deref() != Some(&count.lines) || own.why_not != count.why_not;
        own.lines = Some(Arc::new(count.lines));
        own.why_not = count.why_not;
        is_new
    }
}

pub fn last_count(daemon: &Arc<Daemon>, repo: &RepoId) -> (Arc<Lines>, CountedLines) {
    count_again(daemon, repo);
    let kept = daemon.line_counter().kept();
    let Some(own) = kept.get(repo) else {
        return (Arc::default(), CountedLines::Counting);
    };
    let lines = own.lines.clone();
    let state = match (&lines, &own.why_not) {
        (_, Some(why)) => CountedLines::CantCount { why: why.clone() },
        (Some(_), None) => CountedLines::Counted,
        (None, None) => CountedLines::Counting,
    };
    (lines.unwrap_or_default(), state)
}

pub fn kept_lines(daemon: &Daemon, repo: &RepoId) -> Option<Arc<Lines>> {
    let counter = daemon.line_counter();
    if let Some(lines) = counter.before(repo) {
        return Some(lines);
    }
    let lines = Lines::from_cache(&daemon.config().cache, repo);
    lines.commit.as_ref()?;
    let lines = Arc::new(lines);
    let mut kept = counter.kept();
    let own = kept.entry(repo.clone()).or_default();
    Some(Arc::clone(own.lines.get_or_insert(lines)))
}

fn count_again(daemon: &Arc<Daemon>, repo: &RepoId) {
    if !daemon.line_counter().may_start(repo) {
        return;
    }
    let (daemon, repo) = (Arc::clone(daemon), repo.clone());
    tokio::spawn(async move {
        let has_news = {
            let _one_repo_at_a_time = daemon.line_counter().one_at_a_time.lock().await;
            let count = count(&daemon, &repo).await;
            daemon.line_counter().done(&repo, count)
        };
        if has_news {
            let changed = LearnerChanged {
                repos: vec![repo],
                concepts: Vec::new(),
            };
            daemon.notify_apps(method::LEARNER_CHANGED, changed);
        }
    });
}

async fn count(daemon: &Arc<Daemon>, repo: &RepoId) -> Option<Count> {
    let folder = repo_methods::newest_folder(daemon, repo)?;
    if repo.is_a_folder() {
        return count_a_folder(daemon, folder).await;
    }
    let git = daemon.git().await;
    let counted = {
        let (daemon, repo, folder) = (Arc::clone(daemon), repo.clone(), folder.clone());
        tokio::task::spawn_blocking(move || {
            let cache = &daemon.config().cache;
            let before = daemon.line_counter().before(&repo);
            let before =
                before.map_or_else(|| Lines::from_cache(cache, &repo), Arc::unwrap_or_clone);
            let old_commit = before.commit.clone();
            let lines = Lines::in_git(&git, &folder, before)?;
            if lines.commit != old_commit
                && let Err(error) = lines.keep(cache, &repo)
            {
                tracing::warn!(%repo, %error, "can't keep the lines of a repo");
            }
            let new = NewCommit {
                git: &git,
                folder: &folder,
                lines: &lines,
                last_counted: old_commit,
                known_secrets: &daemon.secret_values(),
            };
            if let Err(error) = daemon.learner().follow_git(&repo, &new) {
                tracing::warn!(%repo, %error, "can't follow the moved files of a repo");
            }
            Ok::<_, crate::git::GitError>(lines)
        })
        .await
        .ok()?
    };
    match counted {
        Ok(lines) => Some(Count {
            lines,
            why_not: None,
        }),
        Err(error) => {
            let paths = daemon.file_lists().files(&folder).await;
            let paths = paths.map(|listed| listed.paths).unwrap_or_default();
            Some(Count {
                lines: Lines::with_no_counts(paths.iter()),
                why_not: Some(error.to_string()),
            })
        }
    }
}

async fn count_a_folder(daemon: &Daemon, folder: PathBuf) -> Option<Count> {
    let listed = match daemon.file_lists().files(&folder).await {
        Ok(listed) => listed,
        Err(error) => {
            return Some(Count {
                lines: Lines::default(),
                why_not: Some(without_code(&error)),
            });
        }
    };
    let counted = move || Lines::in_a_folder(&folder, listed.paths.iter());
    let lines = tokio::task::spawn_blocking(counted).await.ok()?;
    Some(Count {
        lines,
        why_not: None,
    })
}
