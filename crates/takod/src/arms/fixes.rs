use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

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

const LONGEST_READ: Duration = Duration::from_secs(3);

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

struct Heard {
    task: TaskId,
    update: Value,
    turn_was_stopped: bool,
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
        self.blocking(move |own, deadline| {
            let Watching { watch, trees, .. } = &mut *own.watching();
            watch.turn_began(own.still_read(trees, deadline), holds_the_folder);
        })
        .await;
    }

    pub async fn turn_ended(&self) {
        self.blocking(|own, deadline| {
            let Watching { watch, trees, .. } = &mut *own.watching();
            watch.turn_ended(own.still_read(trees, deadline));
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
            .blocking(move |own, deadline| {
                let heard = Heard {
                    task: heard_in,
                    update,
                    turn_was_stopped,
                };
                own.hear_now(&git, heard, deadline)
            })
            .await;
        if let Some(fixed) = heard.flatten() {
            self.keep(&task, &fixed);
        }
    }

    fn still_read<'a>(
        &self,
        trees: &'a mut Option<FolderTrees>,
        deadline: Instant,
    ) -> Option<&'a FolderTrees> {
        self.task_that_learns()?;
        trees.as_mut().map(|trees| trees.until(deadline))
    }

    fn task_that_learns(&self) -> Option<TaskId> {
        let run = self.daemon.runs().get(&self.session)?;
        let learns = run.arm(&self.arm).is_some() && learning::can_still_make_an_item(&run);
        learns.then_some(run.task)
    }

    fn hear_now(&self, git: &Git, heard: Heard, deadline: Instant) -> Option<FixedError> {
        let Watching {
            task: watched_task,
            watch,
            trees,
        } = &mut *self.watching();
        if watched_task.as_ref() != Some(&heard.task) {
            watch.forget();
            *watched_task = Some(heard.task);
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
            trees: trees.as_mut()?.until(deadline),
            is_shown: &is_shown,
            requests: self.requests.as_ref(),
        };
        watch.hear(&watched, &heard.update, heard.turn_was_stopped)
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
        work: impl FnOnce(&ArmFixes, Instant) -> T + Send + 'static,
    ) -> Option<T> {
        let own = self.clone();
        let deadline = Instant::now() + LONGEST_READ;
        let working = tokio::task::spawn_blocking(move || work(&own, deadline));
        working.await.ok()
    }

    fn watching(&self) -> MutexGuard<'_, Watching> {
        self.watching.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::config::Config;
    use crate::loops::record::TaskRun;
    use tako_protocol::repo_settings::LearningDial;

    const WRITE: &str = "write";
    const KEEP: &str = "keep";

    fn run(stages: &[&str]) -> TaskRun {
        let stages = stages.iter().map(|name| {
            let arms = if *name == KEEP { vec![] } else { vec!["maker"] };
            json!({
                "kind": "stage", "name": name, "arms": arms, "runs": "once",
                "model": null, "on_fail": null,
            })
        });
        let run = json!({
            "task": "task-1", "session": "retry", "agent": "codex", "prompt": "Add retry.",
            "model": null, "places": [],
            "arms": [{
                "arm": "maker-1", "name": "maker", "shown_name": "maker", "stage": WRITE,
                "repo": "github.com/example/api", "state": "working", "step": null,
                "steps_done": [], "own_step": null, "handoff": null, "result": null,
                "writes_the_plan": false, "prompt": "",
            }],
            "for_task": {
                "picked_by": "you", "names_only_docs": false, "repos": 1,
                "found": {
                    "intent": "feature", "area": null, "known": false, "stakes": "low",
                },
            },
            "run": {
                "loop_name": "quick", "entries": stages.collect::<Vec<_>>(), "at": 0,
                "times_back": {}, "last_no": null, "state": { "is": "running" },
            },
        });
        let mut run: TaskRun = serde_json::from_value(run).unwrap();
        run.learning.dial = LearningDial::Learn;
        run
    }

    fn is_watched(run: TaskRun) -> bool {
        let home = tempfile::tempdir().unwrap();
        let daemon = Arc::new(Daemon::new(Config::new(home.path().to_path_buf())));
        let (session, arm) = (run.session.clone(), run.arms[0].arm.clone());
        daemon.runs().put(run, &[]);
        let place = Place::YourFolder {
            your_folder: home.path().to_path_buf(),
        };
        let fixes = ArmFixes::new(&daemon, &session, &arm, &place, None);
        fixes.task_that_learns().is_some()
    }

    #[test]
    fn a_loop_with_a_keep_stage_is_watched() {
        assert!(is_watched(run(&[WRITE, KEEP])));
    }

    #[test]
    fn a_loop_with_no_keep_stage_is_not_watched() {
        assert!(!is_watched(run(&[WRITE])));
    }

    #[test]
    fn a_loop_that_has_kept_is_not_watched_anymore() {
        let mut kept = run(&[WRITE, KEEP]);
        kept.learning.has_kept = true;
        assert!(!is_watched(kept));
    }

    #[test]
    fn a_loop_that_teaches_nothing_is_not_watched() {
        let mut ships = run(&[WRITE, KEEP]);
        ships.learning.dial = LearningDial::Ship;
        assert!(!is_watched(ships));
    }
}
