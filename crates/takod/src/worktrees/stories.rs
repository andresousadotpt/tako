use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tako_protocol::method;
use tako_protocol::storage::RepoId;
use tako_protocol::story::{DiffStory, StoryChanged};
use tako_protocol::types::SessionId;

use super::live::everything_shown;
use super::snapshot::milliseconds_now;
use crate::daemon::Daemon;
use crate::sessions::file::SessionFile;
use crate::story::{self, Change};

#[derive(Default)]
struct State {
    changes: HashMap<PathBuf, Change>,
    told: HashMap<SessionId, DiffStory>,
}

struct Told {
    story: DiffStory,
    is_news: bool,
}

#[derive(Default)]
pub struct Stories {
    state: Mutex<State>,
}

impl Stories {
    pub fn keep(&self, change: Change) -> bool {
        let mut state = self.state();
        let is_news = state.changes.get(&change.worktree) != Some(&change);
        if is_news {
            state.changes.insert(change.worktree.clone(), change);
        }
        is_news
    }

    pub fn has(&self, worktree: &Path) -> bool {
        self.state().changes.contains_key(worktree)
    }

    pub fn forget_worktree(&self, worktree: &Path) {
        self.state().changes.remove(worktree);
    }

    pub fn forget_session(&self, session: &SessionId) {
        self.state().told.remove(session);
    }

    fn tell(&self, file: &SessionFile, repo_order: &[RepoId], now: u64) -> Option<Told> {
        let mut state = self.state();
        let changes = everything_shown(file)
            .iter()
            .map(|target| state.changes.get(&target.worktree))
            .collect::<Option<Vec<&Change>>>()?;
        let story = story::tell(&changes, repo_order, file.first_prompt.as_deref());
        let last = state.told.get(&file.session);
        let last_revision = last.map_or(0, |last| last.revision);
        let story = DiffStory {
            revision: last_revision,
            ..story
        };
        if last == Some(&story) {
            return Some(Told {
                story,
                is_news: false,
            });
        }
        let story = DiffStory {
            revision: now.max(last_revision + 1),
            ..story
        };
        state.told.insert(file.session.clone(), story.clone());
        Some(Told {
            story,
            is_news: true,
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn tell_viewers(daemon: &Daemon, session: &SessionId) {
    if daemon.worktrees().viewers_of(session).is_empty() {
        return;
    }
    if let Ok(file) = daemon.session_file(session) {
        story_of(daemon, &file);
    }
}

pub fn story_of(daemon: &Daemon, file: &SessionFile) -> Option<DiffStory> {
    let live = daemon.worktrees();
    let order = repo_order(daemon, file);
    let told = live.stories().tell(file, &order, milliseconds_now())?;
    if told.is_news {
        let changed = StoryChanged {
            session: file.session.clone(),
            revision: told.story.revision,
        };
        let viewers = live.viewers_of(&file.session);
        daemon.notify_connections(&viewers, method::STORY_CHANGED, &changed);
    }
    Some(told.story)
}

pub fn repo_order(daemon: &Daemon, file: &SessionFile) -> Vec<RepoId> {
    let plan = daemon.task(&file.session).and_then(|task| task.plan);
    let in_the_plan = plan.map(|plan| plan.repo_order()).unwrap_or_default();
    let in_the_session = file.repos.iter().map(|entry| entry.repo.clone());
    in_the_plan.into_iter().chain(in_the_session).collect()
}
