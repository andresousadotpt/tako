use gpui::{Pixels, px};
use tako_protocol::blank::Blank;
use tako_protocol::explain::ExplainBack;
use tako_protocol::retro::Retro;
use tako_protocol::task::{LoopRun, LoopRunState, PlanState, Task};

use crate::blank_card::in_thread::{is_in_the_lesson, is_in_the_thread};
use crate::labels::explain::learning_took;
use crate::learning_session::step_card::{Shows, what_shows};
use crate::transcript_view::ROW_GAP;

const GAP_WHILE_A_PLAN_WAITS: Pixels = px(16.);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskRow {
    OnlyReads(String),
    Prompt(String),
    Loop,
    LoopRun,
    EveryArmIsOff,
    Plan,
    YourPart(Box<Blank>),
    ExplainCard(Box<ExplainBack>),
    LearningCard(Shows),
    Compares,
    Retro,
    SavedAsANote,
    Explained,
    LearningTook(String),
    DebtReminder,
    NoPracticeItem,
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
        if task.learning.is_some() {
            return TaskRows::of_a_lesson(task);
        }
        let prompt = TaskRow::Prompt(task.prompt.clone());
        let state = task.plan.as_ref().map(|plan| plan.state);
        let has_no_steps = task.plan.as_ref().is_some_and(|plan| plan.steps.is_empty());
        let mut first = match state {
            None => vec![prompt],
            Some(PlanState::Approved) if has_no_steps => vec![prompt],
            Some(PlanState::Waiting) if task.has_every_arm_off() => {
                vec![prompt, TaskRow::Loop, TaskRow::EveryArmIsOff]
            }
            Some(PlanState::Waiting) => vec![prompt, TaskRow::Loop, TaskRow::Plan],
            Some(PlanState::Writing | PlanState::Stopped | PlanState::Approved) => {
                vec![prompt, TaskRow::Plan]
            }
        };
        if task
            .run
            .as_ref()
            .is_some_and(|run| shows_the_run(run, state))
        {
            first.insert(1, TaskRow::LoopRun);
        }
        let your_part = task.blank.clone().filter(is_in_the_thread);
        let your_part = your_part.map(|blank| TaskRow::YourPart(Box::new(blank)));
        let compares = (!task.compares.is_empty()).then_some(TaskRow::Compares);
        let retro = row_of_the_retro(task.retro);
        let explained = task.explain.as_ref().is_some_and(ExplainBack::is_over);
        let explained = explained.then_some(TaskRow::Explained);
        let took = how_long_learning_took(task).map(TaskRow::LearningTook);
        let has_no_item = task.run.as_ref().is_some_and(|run| run.no_practice_item);
        let no_item = has_no_item.then_some(TaskRow::NoPracticeItem);
        let last = [your_part, compares, retro, explained, took, no_item]
            .into_iter()
            .flatten()
            .collect();
        TaskRows {
            first,
            last,
            is_waiting: state == Some(PlanState::Waiting),
        }
    }

    fn of_a_lesson(task: &Task) -> TaskRows {
        let plan = task.plan.as_ref();
        let is_waiting = plan.is_some_and(|plan| plan.state == PlanState::Waiting);
        let first = [
            Some(TaskRow::Prompt(task.prompt.clone())),
            task.run.is_some().then_some(TaskRow::LoopRun),
            is_waiting.then_some(TaskRow::Plan),
        ];
        let your_part = task.blank.clone().filter(is_in_the_lesson);
        let your_part = your_part.map(|blank| TaskRow::YourPart(Box::new(blank)));
        let explain = task.explain.as_ref().filter(|explain| explain.is_shown());
        let explain = explain.map(|explain| match explain.is_over() {
            true => TaskRow::Explained,
            false => TaskRow::ExplainCard(Box::new(explain.clone())),
        });
        let card = what_shows(task).map(TaskRow::LearningCard);
        let compares = (!task.compares.is_empty()).then_some(TaskRow::Compares);
        let retro = row_of_the_retro(task.retro);
        TaskRows {
            first: first.into_iter().flatten().collect(),
            last: [your_part, compares, explain, retro, card]
                .into_iter()
                .flatten()
                .collect(),
            is_waiting,
        }
    }

    pub fn with_only_reads(mut self, why: Option<String>) -> TaskRows {
        if let Some(why) = why {
            self.first.insert(0, TaskRow::OnlyReads(why));
        }
        self
    }

    pub fn with_the_debt_reminder(mut self, is_shown: bool) -> TaskRows {
        if is_shown {
            let comes_after = |row: &TaskRow| *row == TaskRow::NoPracticeItem;
            let place = self.last.iter().position(comes_after);
            let place = place.unwrap_or(self.last.len());
            self.last.insert(place, TaskRow::DebtReminder);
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

    pub fn strip_row(&self) -> Option<usize> {
        self.first.iter().position(|row| *row == TaskRow::LoopRun)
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

fn row_of_the_retro(retro: Option<Retro>) -> Option<TaskRow> {
    match retro? {
        Retro::Open => Some(TaskRow::Retro),
        Retro::Saved => Some(TaskRow::SavedAsANote),
        Retro::Over => None,
    }
}

fn how_long_learning_took(task: &Task) -> Option<String> {
    let run = task.run.as_ref()?;
    let took = run.took_seconds?;
    let answered = |seconds: u32| (seconds > 0).then_some(seconds);
    let waits = task.guess_to_wait_for().is_some() || task.explain_to_wait_for().is_some();
    let guess = task.guess.as_ref().map_or(0, |guess| guess.seconds);
    let explain = task.explain.as_ref().map_or(0, |explain| explain.seconds);
    let learning = answered(guess + explain + run.flash_round_seconds).filter(|_| !waits)?;
    Some(learning_took(learning, took))
}

fn shows_the_run(run: &LoopRun, plan: Option<PlanState>) -> bool {
    match plan {
        None | Some(PlanState::Approved) => run.state != LoopRunState::WaitsForGo,
        Some(PlanState::Writing | PlanState::Stopped) => run.waits_for_you(),
        Some(PlanState::Waiting) => false,
    }
}

#[cfg(test)]
mod tests {
    use tako_testkit::{LoopMoment, sample_loop, sample_task};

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
    fn after_go_the_strip_takes_the_place_of_the_loop_line() {
        let task = sample_loop(LoopMoment::Running);
        let prompt = TaskRow::Prompt(task.prompt.clone());
        let rows = TaskRows::of(Some(&task));
        assert_eq!(rows.first, [prompt, TaskRow::LoopRun, TaskRow::Plan]);
    }

    #[test]
    fn before_go_the_strip_shows_only_when_the_loop_stopped() {
        let shows = |plan: PlanState, moment: LoopMoment| {
            let mut task = sample_loop(moment);
            task.plan.as_mut().unwrap().state = plan;
            TaskRows::of(Some(&task)).first.contains(&TaskRow::LoopRun)
        };
        for plan in [PlanState::Writing, PlanState::Stopped] {
            assert!(!shows(plan, LoopMoment::Running));
            assert!(shows(plan, LoopMoment::Crashed));
        }
        assert!(!shows(PlanState::Waiting, LoopMoment::Running));
    }

    #[test]
    fn a_loop_with_no_plan_shows_its_strip() {
        let mut task = sample_loop(LoopMoment::Running);
        task.plan = None;
        let rows = TaskRows::of(Some(&task)).first;
        assert_eq!(rows[1..], [TaskRow::LoopRun]);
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
    fn a_flash_round_counts_in_how_long_learning_took() {
        let mut task = sample_loop(LoopMoment::Running);
        let mut takes = |seconds: u32| {
            let run = task.run.as_mut().unwrap();
            (run.took_seconds, run.flash_round_seconds) = (Some(720), seconds);
            TaskRows::of(Some(&task)).last
        };
        assert!(takes(0).is_empty());
        let line = "Learning took 40 seconds of this 12-minute task.".to_string();
        assert_eq!(takes(40), [TaskRow::LearningTook(line)]);
    }

    #[test]
    fn the_debt_reminder_comes_right_under_how_long_learning_took() {
        let mut task = sample_loop(LoopMoment::Running);
        let run = task.run.as_mut().unwrap();
        (run.took_seconds, run.flash_round_seconds) = (Some(720), 40);
        run.no_practice_item = true;
        let rows = TaskRows::of(Some(&task)).with_the_debt_reminder(true);
        let rows = rows.with_the_summary(true).last;
        let after_learning_took = [
            TaskRow::DebtReminder,
            TaskRow::NoPracticeItem,
            TaskRow::Summary,
        ];
        assert_eq!(rows[1..], after_learning_took);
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
