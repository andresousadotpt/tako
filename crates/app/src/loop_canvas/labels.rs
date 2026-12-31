use std::path::Path;

use tako_protocol::CallError;
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::StageRuns;
use tako_protocol::model::ModelSource;
use tako_terminal::visible;

use crate::labels::task::capitalized;
use crate::labels::{AGENTS_DEFAULT_MODEL, home_path};

pub const ARMS_AND_LOOPS: &str = "Arms and loops";
pub const LOOPS: &str = "Loops";
pub const FIT: &str = "Fit";
pub const MODEL_FOR_THIS_LOOP: &str = "Model for this loop";
pub const DRAG_AN_ARM: &str = "Drag an arm onto a stage";
pub const PLUS_GATE: &str = "+ Gate: you check";
pub const PLUS_STAGE: &str = "+ Stage";
pub const NEW_STAGE: &str = "New stage";
pub const NAME_OF_THE_STAGE: &str = "Name of the stage";
pub const THEN_DRAG_AN_ARM: &str = "Then drag an arm here";
pub const A_STAGE_NEEDS_AN_ARM: &str =
    "A stage needs an arm, so tako saves it when you drop the first one.";
pub const PRESS_ENTER_TO_MOVE: &str = "Press ⏎ to move it here";
pub const STAGE_GOES_AWAY: &str = "Stage goes away";
pub const STAGE: &str = "Stage";
pub const NEW_STAGE_MENU: &str = "New stage…";
pub const UNDO_KEYS: &str = "⌘Z";
pub const YOU: &str = "You";
pub const APPROVE_PLAN: &str = "approve plan";
pub const YOU_CHECK: &str = "you check";
pub const SYNCED: &str = "synced";
pub const EDIT_EITHER_SIDE: &str = "Edit either side. The canvas and the file stay the same.";
pub const RUNS_ON: &str = "Runs on";
pub const OPEN_THE_ARMS_FILE: &str = "Open the arm's file";
pub const REMOVE: &str = "Remove";
pub const MODEL: &str = "Model";
pub const RUNS: &str = "Runs";
pub const IF_IT_FAILS: &str = "If it fails";
pub const AT_MOST: &str = "At most";
pub const GO_ON: &str = "Go on";
pub const WHAT_ITS_ARMS_DO: &str = "What its arms do here (optional)";
pub const MOVE_BACK: &str = "← Move";
pub const MOVE_ON: &str = "Move →";
pub const YOUR_TURN: &str = "Your turn";
pub const WHAT_YOU_DO_THERE: &str = "What you do there";
pub const GO_ON_THE_PLAN: &str = "You read the plan, and press Go.";
pub const TAKO_SHIPS_IT: &str = "tako ships this loop";
pub const MAKE_A_COPY: &str =
    "Make a copy to change it. Your copy can be for you, or for one repo.";
pub const COPY: &str = "Copy";
pub const HAS_A_MISTAKE: &str = "The file has a mistake";
pub const YOU_CHANGED_THE_FILE: &str = "You changed the file while you dragged";
pub const NOT_IN_IT: &str = "The canvas shows the file now. Your last change is not in it.";
pub const DO_IT_AGAIN: &str = "Do it again";
pub const PICKS_THE_MODEL: &str = "Its arms use this model, unless an arm sets its own.";
pub const AGENTS_DEFAULT: &str = "Agent's default";
pub const SAME_AS_THE_LOOP: &str = "Same as the loop";
pub const USE_YOUR_DEFAULT: &str = "Use your default";
pub const CANT_SHOW_IT: &str = "tako can't show this loop";
pub const SAVING: &str = "saving…";
pub const STAYED_AS_IT_WAS: &str = "The loop stayed as it was";
pub const CHANGED_WHILE_YOU_TYPED: &str = "The file changed while you typed";
pub const YOUR_TEXT_IS_NOT_IN_IT: &str = "The panel shows the file now. Your text is not in it.";

pub const RUNS_CHOICES: [StageRuns; 3] = [StageRuns::Once, StageRuns::PerRepo, StageRuns::PerStep];
pub const MOST_TIMES: std::ops::RangeInclusive<u8> = 1..=5;

pub fn title(shown_name: &str) -> String {
    format!("{} loop", capitalized(&visible(shown_name)))
}

pub fn title_without_loop(shown_name: &str) -> String {
    capitalized(&visible(shown_name))
}

pub fn press_enter(arm: &str) -> String {
    format!("Press ⏎ to add {arm}")
}

pub fn still_in(stage: &str) -> String {
    let stage = capitalized(&visible(stage));
    format!("Until you press Enter, the arm is still in {stage}. Esc takes you back.")
}

pub fn needs_an_arm(sender: &str, stage: &str) -> String {
    let (sender, stage) = (capitalized(&visible(sender)), capitalized(&visible(stage)));
    format!("{sender} sends work back to {stage}, so {stage} needs an arm.")
}

pub fn moved(arm: &str, stage: &str, gone: Option<&str>, model: Option<&str>) -> String {
    let stage = capitalized(&visible(stage));
    let place = match gone {
        Some(gone) => format!(
            "{arm} is in {stage}. {} is gone.",
            capitalized(&visible(gone))
        ),
        None => format!("{arm} is in {stage} now."),
    };
    match model {
        Some(AGENTS_DEFAULT_MODEL) => format!("{place} It runs on the agent's default model."),
        Some(model) => format!("{place} It runs on {model}."),
        None => place,
    }
}

pub fn place(place: &DefinitionPlace, repo: &str) -> String {
    match place {
        DefinitionPlace::Shipped => "tako".to_string(),
        DefinitionPlace::Yours { .. } => "global".to_string(),
        DefinitionPlace::Repo { .. } => visible(repo),
    }
}

pub fn runs(runs: StageRuns) -> &'static str {
    match runs {
        StageRuns::Once => "Once",
        StageRuns::PerRepo => "Once per repo",
        StageRuns::PerStep => "Once per step",
    }
}

pub fn back_to(stage: &str) -> String {
    format!("Back to {}", capitalized(&visible(stage)))
}

pub fn times(times: u8) -> String {
    match times {
        1 => "1 time".to_string(),
        more => format!("{more} times"),
    }
}

pub fn way_back(from: &str, to: &str, most_times: u8) -> String {
    format!(
        "If {} fails: back to {}, at most {}",
        visible(from),
        capitalized(&visible(to)),
        times(most_times)
    )
}

pub fn of_the_stage(model: &str) -> String {
    format!("Stage: {model}")
}

pub fn asks_for(source: ModelSource, stage: &str, model: &str) -> String {
    match source {
        ModelSource::LoopStage => format!(
            "The {} stage asks for {model}.",
            capitalized(&visible(stage))
        ),
        _ => format!("The loop asks for {model}."),
    }
}

pub const THE_ARM_WINS: &str = "The arm sets its own model, and that wins.";

pub fn mistake(why: &str, shows_an_older_one: bool) -> String {
    match shows_an_older_one {
        true => format!("{why} The canvas shows the last good version."),
        false => why.to_string(),
    }
}

pub fn path(path: Option<&Path>, name: &str) -> String {
    match path {
        Some(path) => visible(&home_path(path, std::env::home_dir().as_deref())),
        None => format!("{}.yaml", visible(name)),
    }
}

pub fn swaps(repo: &str, arm: &str, of: &str) -> String {
    format!(
        "A repo can swap an arm without touching this file: {} uses {} for {}.",
        visible(repo),
        visible(arm),
        visible(of)
    )
}

pub fn foot_runs(runs: StageRuns) -> Option<&'static str> {
    match runs {
        StageRuns::Once => None,
        StageRuns::PerRepo => Some("once per repo"),
        StageRuns::PerStep => Some("once per step"),
    }
}

pub fn cant_change(error: &CallError) -> String {
    match error {
        CallError::Rpc(error) => visible(&error.message),
        other => format!("tako can't change the loop: {other}"),
    }
}

pub fn cant_read(error: &CallError) -> String {
    format!("tako can't read the loop: {error}")
}

pub fn percent(zoom: f32) -> String {
    format!("{}%", (zoom * 100.).round())
}
