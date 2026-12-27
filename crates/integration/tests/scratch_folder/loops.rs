use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::WAIT;
use tako_integration::arms::Arms;
use tako_integration::one_agent::TURN;
use tako_protocol::task::{LoopRunState, Task};

use super::{agent, folder_of, info};

fn task_once(arms: &Arms, is_so: impl Fn(&LoopRunState) -> bool) -> Task {
    let started = Instant::now();
    loop {
        let task = info(arms).task;
        let state = task.as_ref().and_then(|task| task.run.as_ref());
        if state.is_some_and(|run| is_so(&run.state)) {
            return task.unwrap();
        }
        assert!(
            started.elapsed() < WAIT,
            "the loop never got there: {task:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn folders_of_arms(arms: &Arms) -> Vec<PathBuf> {
    let started = info(arms).arms.into_iter();
    let folders = started.map(|arm| arm.worktree.or(arm.your_folder));
    folders.map(|folder| folder.expect("a folder")).collect()
}

#[test]
fn research_runs_to_its_end_with_no_folder() {
    let agent = agent(&TURN.repeat(2));
    let arms = agent.open_in(&[]);
    arms.start("fake", "/research How do B-trees work?");
    let task = task_once(&arms, |state| {
        matches!(state, LoopRunState::WaitsForYou { .. })
    });
    assert_eq!(task.prompt, "How do B-trees work?");

    arms.app.go_on(&arms.session, &task.task, None).unwrap();
    task_once(&arms, |state| *state == LoopRunState::Done);
    let scratch = folder_of(&agent, &arms.session);
    assert_eq!(folders_of_arms(&arms), [scratch.clone(), scratch]);
}

#[test]
fn a_loop_works_in_the_folder_you_added_and_not_in_the_scratch_folder() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    let yours = agent.repo.path();
    arms.app
        .add_folder(&arms.session, yours.to_path_buf())
        .unwrap();
    arms.start("fake", "/urgent Fix the login.");
    let scratch = folder_of(&agent, &arms.session);
    task_once(&arms, |_| true);
    let folders = folders_of_arms(&arms);
    assert!(!folders.is_empty());
    assert!(!folders.contains(&scratch), "{folders:?}");
}
