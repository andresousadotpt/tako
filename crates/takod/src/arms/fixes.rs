use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value;
use tako_protocol::arm::ArmId;
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;
use tako_redact::redact;

use super::place::Place;
use crate::agents::requests::Requests;
use crate::copies::listing::often_holds_secrets;
use crate::daemon::Daemon;
use crate::git::{Git, GitError};
use crate::learning;
use crate::practice::{FixWatch, FixedError, FolderTrees, Watched, is_about_a_call};
use crate::rule_methods::agent_may_read;

#[derive(Clone)]
pub struct ArmFixes {
    daemon: Arc<Daemon>,
    session: SessionId,
    arm: ArmId,
    place: Place,
    requests: Option<Requests>,
    watching: Arc<Mutex<Watching>>,
}

#[derive(Default)]
struct Watching {
    task: Option<TaskId>,
    watch: FixWatch,
    trees: Option<FolderTrees>,
}

impl ArmFixes {
    pub fn new(
        daemon: &Arc<Daemon>,
        session: &SessionId,
        arm: &ArmId,
        place: &Place,
        requests: Option<Requests>,
    ) -> ArmFixes {
        ArmFixes {
            daemon: Arc::clone(daemon),
            session: session.clone(),
            arm: arm.clone(),
            place: place.clone(),
            requests,
            watching: Arc::default(),
        }
    }

    pub async fn turn_began(&self, holds_the_folder: bool) {
        self.blocking(move |own| {
            let Watching { watch, trees, .. } = &mut *own.watching();
            watch.turn_began(trees.as_ref(), holds_the_folder);
        })
        .await;
    }

    pub async fn turn_ended(&self) {
        self.blocking(|own| {
            let Watching { watch, trees, .. } = &mut *own.watching();
            watch.turn_ended(trees.as_ref());
        })
        .await;
    }

    pub async fn hear(&self, update: &Value, turn_was_stopped: bool) {
        if !is_about_a_call(update) {
            return;
        }
        let Some(task) = self.task_that_learns() else {
            return;
        };
        let git = self.daemon.git().await;
        let (update, heard_in) = (update.clone(), task.clone());
        let heard = self
            .blocking(move |own| own.hear_now(&git, heard_in, &update, turn_was_stopped))
            .await;
        if let Some(fixed) = heard.flatten() {
            self.keep(&task, &fixed);
        }
    }

    fn task_that_learns(&self) -> Option<TaskId> {
        let run = self.daemon.runs().get(&self.session)?;
        let learns = run.arm(&self.arm).is_some() && learning::most_items(&run) > 0;
        learns.then_some(run.task)
    }

    fn hear_now(
        &self,
        git: &Git,
        task: TaskId,
        update: &Value,
        turn_was_stopped: bool,
    ) -> Option<FixedError> {
        let Watching {
            task: watched_task,
            watch,
            trees,
        } = &mut *self.watching();
        if watched_task.as_ref() != Some(&task) {
            watch.forget();
            *watched_task = Some(task);
        }
        if trees.is_none() {
            *trees = self
                .trees(git)
                .inspect_err(|error| tracing::warn!(%error, "can't watch a folder for fixes"))
                .ok();
        }
        let folder = self.place.folder();
        let session = self.daemon.session_file(&self.session).ok()?;
        let is_shown = |file: &Path| {
            let file = file.to_path_buf();
            !often_holds_secrets(&file)
                && agent_may_read(&self.daemon, folder, &session.folders, [&file])
        };
        let watched = Watched {
            trees: trees.as_ref()?,
            is_shown: &is_shown,
            requests: self.requests.as_ref(),
        };
        watch.hear(&watched, update, turn_was_stopped)
    }

    fn trees(&self, git: &Git) -> Result<FolderTrees, GitError> {
        let folder = self.place.folder();
        if self.place.worktree().is_some() {
            return FolderTrees::of_a_worktree(git, folder);
        }
        let home = &self.daemon.config().home;
        let copies = self
            .daemon
            .copies()
            .of(git, home, &self.session, folder)
            .map_err(GitError::Files)?;
        FolderTrees::of_a_plain_folder(copies, folder)
    }

    fn keep(&self, task: &TaskId, fixed: &FixedError) {
        let secrets = self.daemon.secret_values();
        let fixed = FixedError {
            error: redact(&fixed.error, &secrets),
            fix: redact(&fixed.fix, &secrets),
            passed_with: redact(&fixed.passed_with, &secrets),
        };
        self.daemon.change_run(&self.session, |run| {
            if run.task == *task {
                run.learning.fixed = Some(fixed);
            }
        });
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&ArmFixes) -> T + Send + 'static,
    ) -> Option<T> {
        let own = self.clone();
        tokio::task::spawn_blocking(move || work(&own)).await.ok()
    }

    fn watching(&self) -> MutexGuard<'_, Watching> {
        self.watching.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
