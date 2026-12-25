use gpui::{Pixels, px};
use tako_protocol::task::{PlanState, Task};

use crate::transcript_view::ROW_GAP;

const GAP_WHILE_A_PLAN_WAITS: Pixels = px(16.);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskRow {
    OnlyReads(String),
    Prompt(String),
    Loop,
    Plan,
    Compares,
    Summary,
    AfterMerge,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskRows {
    pub first: Vec<TaskRow>,
    pub last: Vec<TaskRow>,
    is_waiting: bool,
}

impl TaskRows {
    pub fn of(task: Option<&Task>) -> TaskRows {
        let Some(task) = task else {
            return TaskRows::default();
        };
        let prompt = TaskRow::Prompt(task.prompt.clone());
        let state = task.plan.as_ref().map(|plan| plan.state);
        let has_no_steps = task.plan.as_ref().is_some_and(|plan| plan.steps.is_empty());
        let first = match state {
            None => vec![prompt],
            Some(PlanState::Approved) if has_no_steps => vec![prompt],
            Some(PlanState::Waiting) => vec![prompt, TaskRow::Loop, TaskRow::Plan],
            Some(PlanState::Writing | PlanState::Stopped | PlanState::Approved) => {
                vec![prompt, TaskRow::Plan]
            }
        };
        let last = if task.compares.is_empty() {
            Vec::new()
        } else {
            vec![TaskRow::Compares]
        };
        TaskRows {
            first,
            last,
            is_waiting: state == Some(PlanState::Waiting),
        }
    }

    pub fn with_only_reads(mut self, why: Option<String>) -> TaskRows {
        if let Some(why) = why {
            self.first.insert(0, TaskRow::OnlyReads(why));
        }
        self
    }

    pub fn with_the_summary(mut self, is_shown: bool) -> TaskRows {
        self.last.extend(is_shown.then_some(TaskRow::Summary));
        self
    }

    pub fn with_a_merge(mut self, is_shown: bool) -> TaskRows {
        self.last.extend(is_shown.then_some(TaskRow::AfterMerge));
        self
    }

    pub fn count(&self) -> usize {
        self.first.len() + self.last.len()
    }

    pub fn gap(&self) -> Pixels {
        if self.is_waiting {
            GAP_WHILE_A_PLAN_WAITS
        } else {
            ROW_GAP
        }
    }
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_task;

    use super::*;

    #[test]
    fn a_session_with_no_task_has_no_rows() {
        assert_eq!(TaskRows::of(None), TaskRows::default());
    }

    #[test]
    fn why_arms_only_read_comes_first() {
        let why = TaskRow::OnlyReads("Arms only read in ~ itself".to_string());
        let task = sample_task("plan-waiting");
        let rows = TaskRows::of(Some(&task));
        let with_why = rows
            .clone()
            .with_only_reads(Some("Arms only read in ~ itself".to_string()));
        assert_eq!(with_why.first[0], why);
        assert_eq!(with_why.first[1..], rows.first);
        assert_eq!(rows.clone().with_only_reads(None), rows);
    }

    #[test]
    fn a_plan_that_waits_shows_its_loop() {
        let task = sample_task("plan-waiting");
        let prompt = TaskRow::Prompt(task.prompt.clone());
        let rows = TaskRows::of(Some(&task));
        assert_eq!(rows.first, [prompt, TaskRow::Loop, TaskRow::Plan]);
        assert_eq!(rows.gap(), GAP_WHILE_A_PLAN_WAITS);
    }

    #[test]
    fn after_go_the_prompt_and_the_plan_stay() {
        let task = sample_task("plan-running");
        let prompt = TaskRow::Prompt(task.prompt.clone());
        let rows = TaskRows::of(Some(&task));
        assert_eq!(rows.first, [prompt, TaskRow::Plan]);
        assert_eq!(rows.gap(), ROW_GAP);
    }

    #[test]
    fn after_go_a_plan_with_no_steps_leaves_only_the_prompt() {
        let mut task = sample_task("plan-running");
        task.plan.as_mut().unwrap().steps.clear();
        let prompt = TaskRow::Prompt(task.prompt.clone());
        assert_eq!(TaskRows::of(Some(&task)).first, [prompt]);
    }

    #[test]
    fn a_plan_that_isnt_done_shows_no_loop() {
        for state in [PlanState::Writing, PlanState::Stopped] {
            let mut task = sample_task("plan-waiting");
            task.plan.as_mut().unwrap().state = state;
            let prompt = TaskRow::Prompt(task.prompt.clone());
            assert_eq!(TaskRows::of(Some(&task)).first, [prompt, TaskRow::Plan]);
        }
    }

    #[test]
    fn a_compare_comes_last() {
        let task = sample_task("compare-open");
        let rows = TaskRows::of(Some(&task));
        assert_eq!(rows.last, [TaskRow::Compares]);
        assert_eq!(rows.count(), 3);
        assert!(
            TaskRows::of(Some(&sample_task("plan-running")))
                .last
                .is_empty()
        );
    }
}
