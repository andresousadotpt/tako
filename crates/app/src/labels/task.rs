use tako_protocol::task::{Compare, StepState, Task};

use crate::parts::repo_badge::repo_name;

pub const PLAN_WAITING: &str = "Plan waiting for you";
pub const COMPARE_READY: &str = "Compare ready";

pub fn compare_ready(task: &Task) -> String {
    match working_on(task) {
        Some(working) => format!("{COMPARE_READY} · {working}"),
        None => COMPARE_READY.to_string(),
    }
}

fn working_on(task: &Task) -> Option<String> {
    let open = task.compares.iter().rev().find(|listed| listed.is_open())?;
    let steps = &task.plan.as_ref()?.steps;
    let running = steps.iter().find(|step| step.state == StepState::Running)?;
    let repo = running.repo.as_ref()?;
    Some(arm_on_repo(open, &repo.0))
}

fn arm_on_repo(compare: &Compare, repo: &str) -> String {
    format!("{} on {}", compare.by.name, repo_name(repo))
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_task;

    use super::*;

    #[test]
    fn a_compare_says_where_its_arm_works_now() {
        let task = sample_task("compare-open");
        assert_eq!(compare_ready(&task), "Compare ready · Writer on web");
    }

    #[test]
    fn a_compare_with_no_running_step_says_only_that_its_ready() {
        let mut task = sample_task("compare-open");
        for step in &mut task.plan.as_mut().unwrap().steps {
            step.state = StepState::Done;
        }
        assert_eq!(compare_ready(&task), "Compare ready");
    }
}
