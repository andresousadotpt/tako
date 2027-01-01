use tako_protocol::arm::ArmId;
use tako_protocol::blank::{Blank, BlankState};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Author, LoopRunState, RunStageArmState, Task};

use crate::sample_loop::{LoopMoment, sample_loop};

pub fn sample_blank() -> Blank {
    Blank {
        by: Author {
            name: "Writer".to_string(),
            arm: ArmId("writer-1".to_string()),
        },
        repo: RepoId("github.com/example/sync-service".to_string()),
        path: "src/sync/client.ts".to_string(),
        line: 46,
        name: "giveUp(error, tries)".to_string(),
        decide: "When does the client stop trying? You decide.".to_string(),
        only_line: None,
        state: BlankState::Open,
        versions: None,
    }
}

pub fn sample_task_with_a_blank(state: BlankState) -> Task {
    let mut task = sample_loop(LoopMoment::Running);
    if let Some(run) = &mut task.run
        && state == BlankState::Open
    {
        run.state = LoopRunState::WaitsForYourPart;
        for arm in run.stages.iter_mut().flat_map(|stage| &mut stage.arms) {
            arm.state = RunStageArmState::Done;
        }
    }
    task.blank = Some(Blank {
        state,
        ..sample_blank()
    });
    task
}
