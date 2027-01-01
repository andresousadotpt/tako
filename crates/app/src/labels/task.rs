use tako_protocol::agent::{Agent, model_name, shown_name};
use tako_protocol::model::ModelSetting;
use tako_protocol::storage::{FileError, RepoId};
use tako_protocol::task::{
    ArmOff, ArmSwap, Found, FoundPart, Intent, LoopChoice, LoopLevel, LoopSource, Plan, PlanArm,
    Stakes, StakesWentUp, Step, StepChange, StepSize, StepState, Task,
};
use tako_terminal::visible;

pub type NameOfRepo<'a> = &'a dyn Fn(&RepoId) -> String;

pub const PLAN_WAITING: &str = "Plan waiting for you";
pub const COMPARE_READY: &str = "Compare ready";

pub const PLAN: &str = "Plan";
pub const STEP: &str = "step";
pub const WAITING_FOR_YOU: &str = "Waiting for you";
pub const EASIEST_FIRST: &str = "easiest step first";
pub const HOW_TO_CHANGE_THE_PLAN: &str = "Drag to reorder. Click a step to edit it.";
pub const ADD_A_STEP: &str = "+ Step";
pub const GO: &str = "Go  ⌘↵";
pub const SKIP: &str = "Skip";
pub const UNDO: &str = "Undo";
pub const SKIPPED_BY_YOU: &str = "skipped by you  ·";
pub const EVERY_STEP_IS_SKIPPED: &str = "Every step is skipped. Undo one, or add a step.";
pub const ADD_YOUR_OWN: &str = "Want steps anyway? Add your own.";
pub const STOPPED: &str = "Stopped";
pub const USE_THESE_STEPS: &str = "Use these steps";
pub const TRY_AGAIN: &str = "Try again";
pub const PLAN_AGAIN: &str = "plan again";
pub const STEP_STARTED: &str =
    "That step already started. You can still change the steps after it.";
pub const PLAN_CHANGED: &str =
    "The plan changed after you looked at it. Look again, then press Go.";
pub const GO_OR_ADD_A_STEP: &str = "Press Go to start, or add a step above.";
pub const ENTER_SAVES: &str = "Enter saves. Esc cancels.";
pub const ALL_REPOS: &str = "All repos";
pub const CHANGE: &str = "Change";
pub const TAKO_FOUND: &str = "tako found";
pub const CHANGE_THE_PLAN: &str = "Tell tako what to change in the plan…";
pub const THE_LOOP: &str = "Loop";
pub const EVERY_ARM_IS_OFF: &str = "Every arm in this loop is off";
pub const TURN_ONE_ON: &str = "Turn one on, or pick another loop.";
pub const PICK_ANOTHER_LOOP: &str = "Pick another loop";
pub const WHICH_LOOP_RUNS: &str = "WHICH LOOP RUNS";
pub const ARMS_THIS_LOOP_RUNS: &str = "ARMS THIS LOOP RUNS";
pub const USED: &str = "← used";
pub const NO_ARM_LIMIT: &str = "No arm limit. Stop any arm from its chip while it runs.";
pub const FIRST_MODEL_THAT_IS_SET: &str =
    "Each arm runs on the first model that is set: the arm, the loop, the session, then yours.";
pub const ADD_THE_STEP: &str = "add the step";
pub const USE_THE_STEPS: &str = "use these steps";
pub const START_THE_PLAN: &str = "start the plan";
pub const LOW_STAKES: &str = "Low stakes";
pub const HIGH_STAKES: &str = "High stakes";

const SPLITTER: &str = "Splitter";
const AUTO: &str = "auto";
pub const WRITE_STAGE: &str = "Write";

pub fn written_by(plan: &Plan, has_no_steps: bool) -> String {
    match &plan.by {
        Some(author) if has_no_steps => format!("by the {}", visible(&author.name)),
        Some(author) => format!("by the {} · {EASIEST_FIRST}", visible(&author.name)),
        None if has_no_steps => "no steps".to_string(),
        None => "by you".to_string(),
    }
}

fn writer(plan: &Plan) -> String {
    let name = plan.by.as_ref().map_or(SPLITTER, |by| by.name.as_str());
    visible(name)
}

pub fn is_writing(plan: &Plan) -> String {
    format!(
        "The {} is writing the plan. You can change it when it's done.",
        writer(plan)
    )
}

pub fn stopped_early(plan: &Plan) -> String {
    let before = if plan.steps.is_empty() {
        "before it wrote a step"
    } else {
        "before the plan was done"
    };
    format!("The {} stopped {before}.", writer(plan))
}

pub fn steps_so_far(plan: &Plan) -> Option<String> {
    let count = plan.steps.len();
    (count > 0).then(|| format!("{count} {} so far", steps(count)))
}

pub fn runs_without_steps(plan: &Plan) -> String {
    let no_steps = format!("This task runs without the {SPLITTER}, so the plan has no steps.");
    match first_to_write(plan) {
        Some(arm) => format!("{no_steps} The {} starts when you press Go.", visible(arm)),
        None => no_steps,
    }
}

fn first_to_write(plan: &Plan) -> Option<&str> {
    plan.arms
        .iter()
        .find(|arm| arm.off.is_none() && arm.stage == WRITE_STAGE)
        .map(|arm| arm.name.as_str())
}

pub fn arm_has_stopped(name: &str) -> String {
    let name = visible(name);
    format!("The {name} has stopped. Change the plan above, then press Go.")
}

pub const TURN_ON: &str = "Turn on";

pub fn turn_on(arm: &str) -> String {
    format!("Turn {} on", visible(arm))
}

pub fn in_all_repos(count: usize) -> String {
    match count {
        2 => "In both repos".to_string(),
        count => format!("In all {count} repos"),
    }
}

pub fn cant_turn_on(arm: &str, why: &str) -> String {
    tako_couldnt(&format!("turn the {} on", visible(arm)), why)
}

pub fn tako_couldnt(what: &str, why: &str) -> String {
    format!("tako couldn't {what}: {why}")
}

pub fn save_step(number: usize) -> String {
    format!("save step {number}")
}

pub fn move_step(number: usize) -> String {
    format!("move step {number}")
}

pub fn skip_step(number: usize) -> String {
    format!("skip step {number}")
}

pub fn bring_back_step(number: usize) -> String {
    format!("bring back step {number}")
}

pub fn repo_is_gone(name: &str) -> String {
    format!("{name} isn't in this session anymore. Pick another repo.")
}

fn steps(count: usize) -> &'static str {
    if count == 1 { "step" } else { "steps" }
}

pub fn order_of_repos(plan: &Plan, name_of: NameOfRepo<'_>) -> String {
    let count = plan.steps.len();
    let skipped = count - steps_to_run(plan).count();
    let counted = if skipped == 0 {
        format!("{count} {}", steps(count))
    } else {
        format!("{count} {}, {skipped} skipped", steps(count))
    };
    let repos = plan.repo_order();
    let names: Vec<String> = repos.iter().map(name_of).collect();
    match names.as_slice() {
        [] => counted,
        [only] => format!("{counted} · {only}"),
        [first, others @ ..] => {
            format!("{counted} · {first} first, then {}", others.join(", then "))
        }
    }
}

pub fn progress(plan: &Plan) -> String {
    let done = steps_to_run(plan)
        .filter(|step| step.state == StepState::Done)
        .count();
    format!("{done} of {}", steps_to_run(plan).count())
}

fn steps_to_run(plan: &Plan) -> impl Iterator<Item = &Step> {
    plan.steps
        .iter()
        .filter(|step| step.state != StepState::Skipped)
}

pub fn step_text(step: &Step) -> String {
    visible(&step.text)
}

pub fn step_note(step: &Step) -> &'static str {
    match (step.changed, step.size) {
        (Some(StepChange::Added), _) => "added by you",
        (Some(StepChange::Edited), _) => "edited by you",
        (Some(StepChange::MovedUp), _) => "moved up by you",
        (Some(StepChange::MovedDown), _) => "moved down by you",
        (None, Some(StepSize::Small)) => "small",
        (None, Some(StepSize::Medium)) => "medium",
        (None, Some(StepSize::Large)) => "large",
        (None, None) => "",
    }
}

pub fn new_step(repo: Option<&str>) -> String {
    let place = repo.unwrap_or("every repo");
    format!("New step for {place}. {ENTER_SAVES}")
}

pub fn loop_name(name: &str) -> String {
    format!("{} loop", capitalized(&visible(name)))
}

pub fn why_this_loop(choice: &LoopChoice, name_of: NameOfRepo<'_>) -> String {
    let from = where_the_loop_comes_from(choice, name_of);
    if is_auto(used_level(choice)) {
        return from;
    }
    format!("{from} /{} changes it for this task.", another_loop(choice))
}

pub fn where_the_loop_comes_from(choice: &LoopChoice, name_of: NameOfRepo<'_>) -> String {
    let used = used_level(choice);
    match used.map(|level| (level.from, level.repo.as_ref())) {
        Some((LoopSource::Repo, Some(repo))) => {
            format!("from {}'s settings.", name_of(repo))
        }
        Some((LoopSource::Repo, None)) => "from the repo's settings.".to_string(),
        Some((LoopSource::Task, _)) => "picked for this task.".to_string(),
        Some((LoopSource::Session, _)) => "picked for this session.".to_string(),
        Some((LoopSource::You, _)) if is_auto(used) => {
            "picked by Auto from your prompt.".to_string()
        }
        Some((LoopSource::You, _)) | None => "from your settings.".to_string(),
    }
}

pub fn loop_cant_start(name: &str) -> String {
    format!("The {} can't start", loop_name(name))
}

pub fn why_the_file_is_broken(error: &FileError) -> String {
    let why = visible(&error.message);
    let file = error.path.file_name().unwrap_or_default();
    let file = visible(&file.to_string_lossy());
    let ending = if why.ends_with('.') { "" } else { "." };
    match error.line {
        Some(line) => format!("{why}{ending} Look at line {line} of {file}."),
        None => format!("{why}{ending} Look at {file}."),
    }
}

fn is_auto(level: Option<&LoopLevel>) -> bool {
    level.is_some_and(|level| level.name.as_deref() == Some(AUTO))
}

pub fn used_level(choice: &LoopChoice) -> Option<&LoopLevel> {
    choice.levels.iter().find(|level| level.name.is_some())
}

pub fn level_name(level: LoopSource) -> &'static str {
    match level {
        LoopSource::Task => "This task",
        LoopSource::Session => "This session",
        LoopSource::Repo => "Repo",
        LoopSource::You => "Yours",
    }
}

pub fn level_value(level: &LoopLevel, choice: &LoopChoice, name_of: NameOfRepo<'_>) -> String {
    let Some(name) = &level.name else {
        return not_set(level.from, choice);
    };
    let how = match (level.from, &level.repo) {
        (LoopSource::Task, _) => "picked for this task".to_string(),
        (LoopSource::Session, _) => "picked for this session".to_string(),
        (LoopSource::Repo, Some(repo)) => format!("set in {} settings", name_of(repo)),
        (LoopSource::Repo, None) => "set in the repo's settings".to_string(),
        (LoopSource::You, _) => "your settings".to_string(),
    };
    format!("{} · {how}", capitalized(&visible(name)))
}

fn not_set(level: LoopSource, choice: &LoopChoice) -> String {
    match level {
        LoopSource::Task => {
            format!("not set · type /{} or pick in ⌘K", another_loop(choice))
        }
        LoopSource::Session => "not set · the loop chip in the composer".to_string(),
        LoopSource::Repo | LoopSource::You => "not set".to_string(),
    }
}

pub fn stage(arm: &PlanArm) -> String {
    visible(&arm.stage)
}

pub fn arm_in_the_loop(arm: &PlanArm, name_of: NameOfRepo<'_>) -> String {
    let name = visible(&arm.name);
    let name = match arm.repos.len() {
        repos if repos > 1 && arm.stage == WRITE_STAGE => {
            format!("{name} × {repos}, one per repo")
        }
        _ => name,
    };
    match arm.swaps.as_slice() {
        [] => name,
        [only] => format!("{name}  ·  {}", swapped_arm(only, name_of)),
        several => format!("{name}  ·  {} repos use their own", several.len()),
    }
}

pub fn swapped_in(arm: &PlanArm, name_of: NameOfRepo<'_>) -> Option<String> {
    match arm.swaps.as_slice() {
        [] => None,
        [only] => Some(format!(
            "{} swaps in its own {}.",
            name_of(&only.repo),
            visible(&arm.name.to_lowercase())
        )),
        [first, second] => Some(format!(
            "{}, {}",
            swapped_arm(first, name_of),
            swapped_arm(second, name_of)
        )),
        [first, rest @ ..] => Some(format!(
            "{}, and {} more",
            swapped_arm(first, name_of),
            rest.len()
        )),
    }
}

fn swapped_arm(swap: &ArmSwap, name_of: NameOfRepo<'_>) -> String {
    format!("{} in {}", visible(&swap.name), name_of(&swap.repo))
}

fn off_in(repos: &[RepoId], name_of: NameOfRepo<'_>) -> String {
    match repos {
        [repo] => format!("off in {}'s settings", name_of(repo)),
        repos => {
            let names: Vec<String> = repos.iter().map(name_of).collect();
            format!("off in the settings of {}", super::all_of(&names))
        }
    }
}

pub fn arm_model(arm: &PlanArm, agents: &[Agent], name_of: NameOfRepo<'_>) -> String {
    match &arm.off {
        Some(ArmOff::Session) => "off for this session".to_string(),
        Some(ArmOff::Repos(repos)) => off_in(repos, name_of),
        Some(ArmOff::You) => "off everywhere".to_string(),
        Some(ArmOff::NotNeeded) => "not needed".to_string(),
        None => super::model_and_source(
            visible(&planned_model(&arm.model, agents)),
            arm.model.effort.as_deref().map(visible),
            arm.model_from,
        ),
    }
}

fn planned_model(model: &ModelSetting, agents: &[Agent]) -> String {
    match (&model.agent, &model.name) {
        (agent, Some(id)) => {
            model_name(agents, agent.as_deref().unwrap_or_default(), id).to_string()
        }
        (Some(agent), None) => format!("{} default", shown_name(agents, agent)),
        (None, None) => super::AGENTS_DEFAULT_MODEL.to_string(),
    }
}

fn another_loop(choice: &LoopChoice) -> &'static str {
    if choice.runs == "debug" {
        "feature"
    } else {
        "debug"
    }
}

pub fn found_part(part: FoundPart, found: &Found) -> &'static str {
    match part {
        FoundPart::Intent => intent(found.intent),
        FoundPart::Area => how_known(found),
        FoundPart::Stakes => stakes(found.stakes),
    }
}

pub fn what_the_intent_is_for(intent: Intent) -> &'static str {
    match intent {
        Intent::Feature => "Building something new",
        Intent::Debug => "An error or a bug",
        Intent::Refactor => "An area you know well",
        Intent::Research => "A question",
        Intent::Learning => "A session only for learning",
        Intent::Explore => "A new codebase",
        Intent::Urgent => "A hotfix",
    }
}

pub fn do_you_know_it(known: bool) -> &'static str {
    if known { "I know it" } else { "New to me" }
}

pub fn what_knowing_it_changes(known: bool) -> &'static str {
    if known {
        "No Reader, unless you have more repos"
    } else {
        "A Reader looks around first"
    }
}

pub fn intent(intent: Intent) -> &'static str {
    match intent {
        Intent::Feature => "Feature",
        Intent::Debug => "Debug",
        Intent::Research => "Research",
        Intent::Learning => "Learning",
        Intent::Explore => "Explore",
        Intent::Refactor => "Refactor",
        Intent::Urgent => "Urgent",
    }
}

pub fn area(found: &Found) -> String {
    visible(found.area.as_deref().unwrap_or("whole repo"))
}

fn how_known(found: &Found) -> &'static str {
    if found.known {
        "you know it"
    } else {
        "new area"
    }
}

pub fn stakes(stakes: Stakes) -> &'static str {
    match stakes {
        Stakes::Low => LOW_STAKES,
        Stakes::High => HIGH_STAKES,
    }
}

pub fn what_stakes_mean(stakes: Stakes) -> &'static str {
    match stakes {
        Stakes::Low => "Nothing here is on the stakes list",
        Stakes::High => "Explain back comes before you approve",
    }
}

pub const HIGH_STAKES_NOW: &str = "High stakes now";
pub const ADD_ARM: &str = "Add";
pub const REMOVE_ARM: &str = "Remove";
pub const ADD_IS_FOR_THIS_TASK: &str = "Add starts it for this task only.";
pub const HOLDS_FOR_THIS_TASK: &str =
    "It holds for the rest of this task. Your files stay as they are.";
pub const FOR_THIS_TASK_ONLY: &str = "For this task only.";

pub fn why_the_stakes_went_up(why: &StakesWentUp) -> String {
    let (name, path) = (visible(&why.name), visible(&why.path));
    format!("The {name} changed {path}. You explain it back before you approve.")
}

pub fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

pub fn compare_ready(task: &Task, name_of: NameOfRepo<'_>) -> String {
    match working_on(task, name_of) {
        Some(working) => format!("{COMPARE_READY} · {working}"),
        None => COMPARE_READY.to_string(),
    }
}

fn working_on(task: &Task, name_of: NameOfRepo<'_>) -> Option<String> {
    let open = task.compares.iter().rev().find(|listed| listed.is_open())?;
    let steps = &task.plan.as_ref()?.steps;
    let running = steps.iter().find(|step| step.state == StepState::Running)?;
    let repo = running.repo.as_ref()?;
    Some(format!("{} on {}", open.by.name, name_of(repo)))
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_task;

    use super::*;
    use crate::parts::repo_badge::repo_name;

    fn plan(name: &str) -> Plan {
        sample_task(name).plan.unwrap()
    }

    fn name_of(repo: &RepoId) -> String {
        repo_name(&repo.0).to_string()
    }

    fn repo(name: &str) -> Option<RepoId> {
        Some(RepoId(format!("github.com/example/{name}")))
    }

    #[test]
    fn a_waiting_plan_says_who_wrote_it() {
        let mut plan = plan("plan-waiting");
        assert_eq!(
            written_by(&plan, false),
            "by the Splitter · easiest step first"
        );
        assert_eq!(written_by(&plan, true), "by the Splitter");
        plan.by = None;
        assert_eq!(written_by(&plan, false), "by you");
        assert_eq!(written_by(&plan, true), "no steps");
    }

    #[test]
    fn hidden_characters_show_in_the_text_of_a_step() {
        let mut step = plan("plan-waiting").steps.remove(0);
        step.text = "Send\u{200b} a \u{202e}key 👨\u{200d}👩".to_string();
        assert_eq!(step_text(&step), "Send<U+200B> a <U+202E>key 👨\u{200d}👩");
    }

    #[test]
    fn hidden_characters_show_in_the_name_of_an_arm() {
        let mut plan = plan("plan-waiting");
        plan.by.as_mut().unwrap().name = "Split\u{200b}ter".to_string();
        for arm in &mut plan.arms {
            arm.name = "Wri\u{3164}ter".to_string();
        }
        for (shown, name) in [
            (written_by(&plan, false), "Split<U+200B>ter"),
            (written_by(&plan, true), "Split<U+200B>ter"),
            (is_writing(&plan), "Split<U+200B>ter"),
            (stopped_early(&plan), "Split<U+200B>ter"),
            (arm_has_stopped("Split\u{200b}ter"), "Split<U+200B>ter"),
            (runs_without_steps(&plan), "Wri<U+3164>ter"),
        ] {
            assert!(shown.contains(name), "{shown}");
        }
    }

    #[test]
    fn hidden_characters_show_in_the_loop_line_and_the_loop_panel() {
        let mut plan = plan("plan-waiting");
        let hidden = |name: &str| format!("{name}\u{200b}x");
        let shown = |name: &str| format!("{name}<U+200B>x");
        assert_eq!(loop_name(&hidden("fast")), shown("Fast") + " loop");
        assert_eq!(loop_name("\u{200b}fast"), "<U+200B>fast loop");
        for mut level in plan.loop_choice.levels.clone() {
            level.name = Some(hidden("fast"));
            let value = level_value(&level, &plan.loop_choice, &name_of);
            assert!(value.starts_with(&shown("Fast")), "{value}");
        }
        plan.found.area = Some(hidden("src/sync"));
        assert_eq!(area(&plan.found), shown("src/sync"));

        let mut arm = plan.arms.remove(0);
        arm.name = hidden("Writer");
        arm.stage = hidden("Write");
        arm.off = None;
        arm.model.agent = None;
        arm.model.name = Some(hidden("model"));
        arm.model.effort = Some(hidden("high"));
        let swap = |repo_name: &str| ArmSwap {
            repo: repo(repo_name).unwrap(),
            name: hidden("ui"),
        };
        assert_eq!(stage(&arm), shown("Write"));
        let model = format!("{} · {}", shown("model"), shown("high"));
        assert!(arm_model(&arm, &[], &name_of).starts_with(&model));
        arm.swaps = vec![swap("web")];
        let expected = format!("{}  ·  {} in web", shown("Writer"), shown("ui"));
        assert_eq!(arm_in_the_loop(&arm, &name_of), expected);
        let note = swapped_in(&arm, &name_of).unwrap();
        assert_eq!(note, format!("web swaps in its own {}.", shown("writer")));
        arm.swaps.push(swap("docs"));
        let note = swapped_in(&arm, &name_of).unwrap();
        assert_eq!(note, format!("{0} in web, {0} in docs", shown("ui")));
        arm.stage = WRITE_STAGE.to_string();
        arm.swaps.clear();
        arm.repos = vec![repo("web").unwrap(), repo("docs").unwrap()];
        let expected = format!("{} × 2, one per repo", shown("Writer"));
        assert_eq!(arm_in_the_loop(&arm, &name_of), expected);
    }

    #[test]
    fn a_plan_that_isnt_done_says_what_its_arm_does() {
        let mut plan = plan("plan-waiting");
        assert_eq!(
            is_writing(&plan),
            "The Splitter is writing the plan. You can change it when it's done."
        );
        assert_eq!(steps_so_far(&plan).unwrap(), "4 steps so far");
        assert_eq!(
            stopped_early(&plan),
            "The Splitter stopped before the plan was done."
        );
        plan.steps.truncate(1);
        assert_eq!(steps_so_far(&plan).unwrap(), "1 step so far");
        plan.steps.clear();
        assert_eq!(steps_so_far(&plan), None);
        assert_eq!(
            stopped_early(&plan),
            "The Splitter stopped before it wrote a step."
        );
    }

    #[test]
    fn a_plan_with_no_steps_names_the_arm_that_starts() {
        let mut plan = plan("plan-waiting");
        plan.steps.clear();
        assert_eq!(
            runs_without_steps(&plan),
            "This task runs without the Splitter, so the plan has no steps. The Writer starts when you press Go."
        );
        plan.arms.retain(|arm| arm.stage != WRITE_STAGE);
        assert_eq!(
            runs_without_steps(&plan),
            "This task runs without the Splitter, so the plan has no steps."
        );
    }

    #[test]
    fn a_running_plan_says_which_repo_comes_first() {
        let mut plan = plan("plan-running");
        assert_eq!(
            order_of_repos(&plan, &name_of),
            "4 steps · sync-service first, then web"
        );
        plan.steps[1].repo = repo("api");
        assert_eq!(
            order_of_repos(&plan, &name_of),
            "4 steps · sync-service first, then api, then web"
        );
        plan.steps.truncate(1);
        assert_eq!(order_of_repos(&plan, &name_of), "1 step · sync-service");
        plan.steps[0].repo = None;
        assert_eq!(order_of_repos(&plan, &name_of), "1 step");
    }

    #[test]
    fn a_skipped_step_doesnt_count() {
        let mut plan = plan("plan-running");
        assert_eq!(progress(&plan), "2 of 4");
        plan.steps[3].state = StepState::Skipped;
        assert_eq!(progress(&plan), "2 of 3");
        assert_eq!(
            order_of_repos(&plan, &name_of),
            "4 steps, 1 skipped · sync-service"
        );
    }

    #[test]
    fn a_step_you_changed_says_so_in_place_of_its_size() {
        let mut step = plan("plan-waiting").steps.remove(0);
        assert_eq!(step_note(&step), "small");
        let changes = [
            (StepChange::Added, "added by you"),
            (StepChange::Edited, "edited by you"),
            (StepChange::MovedUp, "moved up by you"),
            (StepChange::MovedDown, "moved down by you"),
        ];
        for (change, expected) in changes {
            step.changed = Some(change);
            assert_eq!(step_note(&step), expected);
        }
    }

    #[test]
    fn a_new_step_names_its_repo() {
        assert_eq!(
            new_step(Some("api")),
            "New step for api. Enter saves. Esc cancels."
        );
        assert_eq!(
            new_step(None),
            "New step for every repo. Enter saves. Esc cancels."
        );
    }

    #[test]
    fn the_loop_line_says_which_level_chose_the_loop() {
        let mut choice = plan("plan-waiting").loop_choice;
        assert_eq!(loop_name(&choice.runs), "Feature loop");
        assert_eq!(
            why_this_loop(&choice, &name_of),
            "from sync-service's settings. /debug changes it for this task."
        );
        choice.runs = "debug".to_string();
        choice.levels[0].name = Some("debug".to_string());
        assert_eq!(
            why_this_loop(&choice, &name_of),
            "picked for this task. /feature changes it for this task."
        );
    }

    #[test]
    fn a_broken_loop_file_says_where_to_look() {
        let mut error = FileError {
            path: "/repos/api/.tako/loops/careful.yaml".into(),
            line: Some(14),
            column: None,
            message: "No arm is named reveiwer.".to_string(),
        };
        assert_eq!(
            why_the_file_is_broken(&error),
            "No arm is named reveiwer. Look at line 14 of careful.yaml."
        );
        error.line = None;
        error.message = "It has no stage".to_string();
        assert_eq!(
            why_the_file_is_broken(&error),
            "It has no stage. Look at careful.yaml."
        );
        assert_eq!(loop_cant_start("careful"), "The Careful loop can't start");
    }

    #[test]
    fn a_loop_you_didnt_set_comes_from_auto_or_your_settings() {
        let mut choice = plan("plan-waiting").loop_choice;
        choice.levels[2].name = None;
        let why = |choice: &LoopChoice| {
            why_this_loop(choice, &name_of)
                .split(". ")
                .next()
                .unwrap()
                .to_string()
        };
        assert_eq!(why(&choice), "picked by Auto from your prompt.");
        choice.levels[3].name = Some("feature".to_string());
        assert_eq!(why(&choice), "from your settings");
        choice.levels[1].name = Some("feature".to_string());
        assert_eq!(why(&choice), "picked for this session");
    }

    #[test]
    fn the_found_row_names_the_area_and_if_you_know_it() {
        let mut found = plan("plan-waiting").found;
        assert_eq!(area(&found), "src/sync/");
        assert_eq!(how_known(&found), "new area");
        found.area = None;
        found.known = true;
        assert_eq!(area(&found), "whole repo");
        assert_eq!(how_known(&found), "you know it");
    }

    #[test]
    fn a_compare_says_where_its_arm_works_now() {
        let task = sample_task("compare-open");
        assert_eq!(
            compare_ready(&task, &name_of),
            "Compare ready · Writer on web"
        );
    }

    #[test]
    fn a_compare_with_no_running_step_says_only_that_its_ready() {
        let mut task = sample_task("compare-open");
        for step in &mut task.plan.as_mut().unwrap().steps {
            step.state = StepState::Done;
        }
        assert_eq!(compare_ready(&task, &name_of), "Compare ready");
    }

    fn values(plan: &Plan) -> Vec<String> {
        let choice = &plan.loop_choice;
        choice
            .levels
            .iter()
            .map(|level| level_value(level, choice, &name_of))
            .collect()
    }

    #[test]
    fn each_level_says_what_it_sets() {
        let mut plan = plan("plan-waiting");
        assert_eq!(
            values(&plan),
            [
                "not set · type /debug or pick in ⌘K",
                "not set · the loop chip in the composer",
                "Feature · set in sync-service settings",
                "Auto · your settings",
            ]
        );
        let levels = &mut plan.loop_choice.levels;
        levels[0].name = Some("debug".to_string());
        levels[1].name = Some("explore".to_string());
        levels[2].name = None;
        assert_eq!(
            values(&plan)[..3],
            [
                "Debug · picked for this task",
                "Explore · picked for this session",
                "not set",
            ]
        );
    }

    #[test]
    fn an_arm_that_writes_says_it_runs_once_per_repo() {
        let mut arms = plan("plan-waiting").arms;
        assert_eq!(arm_in_the_loop(&arms[0], &name_of), "Reader");
        assert_eq!(
            arm_in_the_loop(&arms[2], &name_of),
            "Writer × 3, one per repo"
        );
        arms[2].repos.truncate(1);
        assert_eq!(arm_in_the_loop(&arms[2], &name_of), "Writer");
    }

    #[test]
    fn an_arm_names_the_repos_that_swap_it() {
        let mut reviewer = plan("plan-waiting").arms[4].clone();
        assert_eq!(
            arm_in_the_loop(&reviewer, &name_of),
            "Reviewer  ·  rust-reviewer in api"
        );
        assert_eq!(
            swapped_in(&reviewer, &name_of).unwrap(),
            "api swaps in its own reviewer."
        );
        let swap = |repo_name: &str, arm: &str| ArmSwap {
            repo: repo(repo_name).unwrap(),
            name: arm.to_string(),
        };
        reviewer.swaps.push(swap("web", "ui-reviewer"));
        assert_eq!(
            arm_in_the_loop(&reviewer, &name_of),
            "Reviewer  ·  2 repos use their own"
        );
        assert_eq!(
            swapped_in(&reviewer, &name_of).unwrap(),
            "rust-reviewer in api, ui-reviewer in web"
        );
        reviewer.swaps.push(swap("docs", "docs-reviewer"));
        assert_eq!(
            swapped_in(&reviewer, &name_of).unwrap(),
            "rust-reviewer in api, and 2 more"
        );
        reviewer.swaps.clear();
        assert_eq!(swapped_in(&reviewer, &name_of), None);
    }

    #[test]
    fn an_arm_says_its_model_or_why_its_off() {
        let mut arms = plan("plan-waiting").arms;
        assert_eq!(
            arm_model(&arms[0], &[], &name_of),
            "sonnet · low · from the arm"
        );
        assert_eq!(
            arm_model(&arms[2], &[], &name_of),
            "codex default · high · from the arm"
        );
        arms[2].model.agent = None;
        assert_eq!(
            arm_model(&arms[2], &[], &name_of),
            "The agent's default model · high · from the arm"
        );
        assert_eq!(arm_model(&arms[5], &[], &name_of), "off for this session");
        let mut off_in = |names: &[&str]| {
            let repos = names.iter().map(|name| repo(name).unwrap());
            arms[5].off = Some(ArmOff::Repos(repos.collect()));
            arm_model(&arms[5], &[], &name_of)
        };
        assert_eq!(off_in(&["sync-service"]), "off in sync-service's settings");
        assert_eq!(
            off_in(&["sync-service", "web", "api"]),
            "off in the settings of sync-service, web, and api"
        );
    }
}
