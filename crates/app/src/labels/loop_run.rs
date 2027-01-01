use tako_protocol::task::{LoopRun, LoopRunState, LoopStopped, Plan, RunStageArm, StepState};
use tako_terminal::visible;

pub const YOUR_TURN: &str = "Your turn";
pub const CONTINUE: &str = "Continue  ⌘↵";
pub const GO_ON: &str = "Go on";
pub const SHOW: &str = "Show";
pub const GO_ON_WITHOUT_IT: &str = "Go on without it";
pub const WHAT_IT_CHANGED_STAYS: &str = "What it changed stays. You can also send it a prompt.";
pub const THE_LOOP_STOPPED: &str = "The loop stopped";
pub const NO_RESULT: &str = "No result";
pub const NO_DECISIONS: &str = "No decisions";
pub const HANDED_OVER_NO_DECISIONS: &str = "It handed over no decisions.";
pub const COUNTS_AS_YES: &str = "This counts as yes. Read what it wrote, and review the diff.";
pub const YOUR_TURN_IN_THE_LOOP: &str = "Your turn in the loop";
const LOOP_STOPPED: &str = "Loop stopped";
const GO_ON_WITH_THE_LOOP: &str = "go on with the loop";

pub fn write_to(names: &[String]) -> String {
    format!("Write to {} (optional)", each_with_the(names))
}

pub fn to(names: &[String]) -> String {
    format!("To {}", each_with_the(names))
}

fn each_with_the(names: &[String]) -> String {
    let names: Vec<String> = names
        .iter()
        .map(|name| format!("the {}", visible(name)))
        .collect();
    super::all_of(&names)
}

pub fn stages_done(count: usize) -> String {
    format!("{count} done")
}

pub fn round(round: u32, most_rounds: u32) -> String {
    format!("Round {round} of {most_rounds}")
}

pub fn step_of(arm: &RunStageArm, plan: Option<&Plan>) -> Option<String> {
    let step = arm.step.as_ref()?;
    let is_its_own = |repo: Option<&_>| repo.is_none_or(|repo| *repo == arm.repo);
    let steps: Vec<_> = plan?
        .steps
        .iter()
        .filter(|step| step.state != StepState::Skipped && is_its_own(step.repo.as_ref()))
        .collect();
    let place = steps.iter().position(|listed| listed.step == *step)?;
    Some(format!("step {} of {}", place + 1, steps.len()))
}

pub fn said_no(name: &str, times: u32) -> String {
    let name = visible(name);
    if times > 1 {
        format!("The {name} said no {times} times")
    } else {
        format!("The {name} said no")
    }
}

pub fn go_on_or_tell(name: &str) -> String {
    format!("Go on, or tell the {} below what to change.", visible(name))
}

pub fn you_stopped(name: &str) -> String {
    format!("You stopped the {}", visible(name))
}

pub fn goes_on_when_done(name: &str) -> String {
    format!("The loop goes on when the {} is done.", visible(name))
}

pub fn tako_stopped_during(arm: Option<&RunStageArm>, plan: Option<&Plan>) -> String {
    let Some(arm) = arm else {
        return "tako stopped while the loop ran.".to_string();
    };
    let name = visible(&arm.name);
    match step_of(arm, plan) {
        Some(step) => format!("tako stopped while the {name} was on {step}."),
        None => format!("tako stopped while the {name} worked."),
    }
}

pub fn has_failed(name: &str) -> String {
    format!("{} failed", visible(name))
}

pub const ONLY_WHAT_A_SOURCE_SHOWS: &str = "tako teaches only what a source shows.";

pub fn no_source_for(topic: &str) -> String {
    format!(
        "No source for “{}” in this repo or on the web",
        visible(topic)
    )
}

pub fn couldnt_go_on(why: &str) -> String {
    super::task::tako_couldnt(GO_ON_WITH_THE_LOOP, why)
}

pub fn waits_in_the_sidebar(run: Option<&LoopRun>) -> String {
    match run.map(|run| &run.state) {
        Some(LoopRunState::Stopped { why }) => match why {
            LoopStopped::ArmFailed { name, .. } => has_failed(name),
            LoopStopped::SaidNoTooOften { name, .. } => {
                format!("{LOOP_STOPPED}: {} said no", visible(name))
            }
            LoopStopped::ByYou { .. } | LoopStopped::TakodCrashed | LoopStopped::NoSource => {
                LOOP_STOPPED.to_string()
            }
        },
        Some(LoopRunState::WaitsForYourPart) => super::blank::IN_THE_SIDEBAR.to_string(),
        _ => YOUR_TURN_IN_THE_LOOP.to_string(),
    }
}

pub fn works_on(arm: &RunStageArm, plan: Option<&Plan>) -> Option<String> {
    let step = step_of(arm, plan)?;
    Some(format!("{} · {step}", visible(&arm.name)))
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm::ArmId;
    use tako_protocol::storage::RepoId;
    use tako_protocol::task::{RunStageArmState, StepId};
    use tako_testkit::sample_task;

    use super::*;

    fn writer_on(step: &str) -> RunStageArm {
        RunStageArm {
            arm: ArmId("writer-1".to_string()),
            name: "Writer".to_string(),
            repo: RepoId("github.com/example/sync-service".to_string()),
            step: Some(StepId(step.to_string())),
            state: RunStageArmState::Working,
            handed_over_no_decisions: false,
        }
    }

    #[test]
    fn a_step_counts_only_the_steps_of_the_arms_repo() {
        let mut plan = sample_task("plan-running").plan.unwrap();
        let step = |arm: &RunStageArm, plan: &Plan| step_of(arm, Some(plan));
        assert_eq!(step(&writer_on("s3"), &plan).unwrap(), "step 3 of 3");
        assert_eq!(step(&writer_on("s4"), &plan), None);
        plan.steps[1].state = StepState::Skipped;
        assert_eq!(step(&writer_on("s3"), &plan).unwrap(), "step 2 of 2");
    }

    #[test]
    fn a_crash_says_what_the_arm_was_on() {
        let plan = sample_task("plan-running").plan.unwrap();
        let mut writer = writer_on("s3");
        assert_eq!(
            tako_stopped_during(Some(&writer), Some(&plan)),
            "tako stopped while the Writer was on step 3 of 3."
        );
        writer.step = None;
        assert_eq!(
            tako_stopped_during(Some(&writer), Some(&plan)),
            "tako stopped while the Writer worked."
        );
        assert_eq!(
            tako_stopped_during(None, None),
            "tako stopped while the loop ran."
        );
    }

    #[test]
    fn one_no_has_no_count() {
        assert_eq!(said_no("Reviewer", 1), "The Reviewer said no");
        assert_eq!(said_no("Reviewer", 2), "The Reviewer said no 2 times");
    }

    #[test]
    fn a_name_from_a_file_shows_its_hidden_characters() {
        assert_ne!(
            you_stopped("Te\u{202e}ster"),
            "You stopped the Te\u{202e}ster"
        );
    }

    #[test]
    fn your_words_name_who_reads_them() {
        let names = ["Reviewer", "Skeptic"].map(str::to_string);
        assert_eq!(write_to(&names[..1]), "Write to the Reviewer (optional)");
        assert_eq!(to(&names), "To the Reviewer and the Skeptic");
    }
}
