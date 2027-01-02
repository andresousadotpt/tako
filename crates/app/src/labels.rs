use std::collections::BTreeSet;
use std::fmt;
use std::ops::RangeInclusive;
use std::path::Path;

use agent_client_protocol_schema::v1::{ToolCallLocation, ToolCallStatus};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;
use tako_app::live_sessions::{Starting, StartsIn};
use tako_protocol::agent::{Agent, PermissionMode, model_name, shown_name};
use tako_protocol::arm::{ArmFailed, ArmId, WritesInYourFolderUpdate};
use tako_protocol::diff::{NoLines, NoText};
use tako_protocol::file::MAX_FILES_PER_FOLDER;
use tako_protocol::mode::{ArmModeOutcome, ModeOutcome};
use tako_protocol::model::{ArmModel, ModelSetting, ModelSource};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::rule::RuleScope;
use tako_protocol::session::{ArmPause, ArmState, SessionArm};
use tako_protocol::terminal::TerminalExit;
use tako_protocol::trust::ArmConfig;
use tako_protocol::{CallError, code};
use tako_terminal::{Address, Link, visible, visible_lines};

use crate::parts::dropdown::CHEVRON;
use crate::story_files::Modes;
use crate::story_order::Section;

pub mod activity;
pub mod agent_catalog;
pub mod blank;
pub mod brain_map;
pub mod clear_card;
pub mod compare;
pub mod evidence;
pub mod explain;
pub mod first_commit;
pub mod flash_round;
pub mod getting_an_agent;
pub mod guess;
pub mod keep_rule;
pub mod learning_session;
pub mod loop_run;
pub mod menu_bar;
pub mod notes;
pub mod palette_loops;
pub mod plain_folder;
pub mod practice;
pub mod progress;
pub mod pull_request_story;
pub mod push;
pub mod retro;
pub mod save_as_folder;
pub mod scratch;
pub mod symbol_search;
pub mod task;
pub mod text_search;
pub mod trace;
pub mod undo;
pub mod usage;

pub const THREAD: &str = "Thread";
pub const EDITOR: &str = "Editor";
pub const DIFF: &str = "Diff";
pub const FROM_YOUR_PROMPT: &str = "From your prompt";
pub const TERMINAL: &str = "Terminal";
pub const GO_TO_THE_END: &str = "Go to the end";
pub const NO_TERMINAL: &str = "No terminal yet";
pub const NO_TERMINAL_MEANS: &str =
    "Your own shell, in this session. It keeps running when you quit tako.";
pub const LOST_TERMINAL: &str = "Lost the terminal.";
pub const CLOSE: &str = "Close";
pub const ENDED: &str = "ended";
pub const ANOTHER_FOLDER: &str = "Another folder";
pub const PLUS_NEW: &str = "+ New";
pub const SESSION_FOLDERS: &str = "Session folders";
pub const WORKTREES_OF_THE_ARMS: &str = "Worktrees of the arms";
pub const CLOSE_TERMINAL: &str = "Close this terminal?";
pub const KEEP_OPEN: &str = "Keep open";
pub const CLOSE_AND_STOP: &str = "Close and stop it";
pub const RESTART_TAKOD: &str = "Restart takod?";
pub const RESTART_ENDS_SHELLS: &str = "These shells will end. Arms that work now finish first.";
pub const RESTART_ENDS_TERMINALS: &str =
    "These terminals will end. Arms that work in tako finish first.";
pub const EXIT_THE_CLI: &str = "Exit the CLI to use this arm in tako";
pub const NOT_NOW: &str = "Not now";
pub const TRUST: &str = "Trust";
pub const TRUST_AND_START: &str = "Trust and start";
pub const REVIEW: &str = "Review";
pub const WHAT_TAKO_RUNS: &str = "What tako runs";
pub const NEW_FILE: &str = "New";
pub const REMOVED_FILE: &str = "Removed";
pub const SHOW_ALL: &str = "Show all";
pub const SHOW_LESS: &str = "Show less";
pub const SCROLL_TO_READ: &str = "Scroll to read the rest";
pub const CONFIG_OFF: &str = "config off";
pub const RESTART: &str = "Restart";
pub const PASTE: &str = "Paste";
pub const PASTE_RUNS_LINES: &str = "This program can run each line as soon as you paste it.";
pub const FILES: &str = "Files";
pub const PULL_REQUESTS: &str = "Pull requests";
pub const NO_CHANGES: &str = "No changes yet";
pub const NO_CHANGES_MEANS: &str = "When an arm changes a file, its diff shows here.";
pub const NO_ARMS_MEANS: &str = "Send a message to start an arm. Its changes show here.";
pub const NO_CHANGED_FILES: &str = "No changed files yet";
pub const LOADING_DIFF: &str = "Loading…";
pub const TOO_BIG: &str = "Too big to show.";
pub const OPEN_IT_IN_THE_EDITOR: &str = "Open it in the editor";
pub const DIFF_FAILED: &str = "tako couldn't load this diff";
pub const OPEN_FILE: &str = "Open file";
pub const CHANGES_FAILED: &str = "tako couldn't load the changes";
pub const NO_ANSWER_IN_TIME: &str = "takod didn't answer in time.";
pub const TRY_AGAIN: &str = "Try again";
pub const WORKTREE_GONE: &str = "The worktree is gone.";
pub const WORKTREE_GONE_MEANS: &str =
    "tako can't show its changes. The arm in it can't start again.";
pub const NEW_ARM: &str = "+ Arm";
pub const LOADING_SESSION: &str = "Loading the session…";
pub const LOADING_TRANSCRIPT: &str = "Loading the transcript…";
pub const NEW_ARM_PLACEHOLDER: &str = "What do you want to do?";
pub const CANCEL_HINT: &str = "Press Esc to cancel the turn.";
pub const NO_AGENT_READY: &str = "No agent is ready to start an arm.";
pub const THOUGHT: &str = "Thought";
pub const CANCEL: &str = "Cancel";
pub const SEND: &str = "Send";
pub const ALLOW_ONCE: &str = "Allow once";
pub const ALWAYS_ALLOW: &str = "Always allow";
pub const DENY: &str = "Deny";
pub const GLOBAL_SCOPE: &str = "Global";
pub const RULE: &str = "rule";
pub const ADD_AND_ALLOW: &str = "Add and allow";
pub const ALWAYS_ALLOW_NOTE: &str =
    "Always allow adds a rule, then allows this run. Edit the rule first if you want.";
pub const RULE_HEADING: &str = "Rule";
pub const SAVE_IN_HEADING: &str = "Save in";
pub const NO_RULE: &str = "Write a rule, or cancel.";
pub const NEEDS_YOU: &str = "Needs you";
pub const RUNNING: &str = "Running";
pub const DONE: &str = "Done";
pub const SESSIONS: &str = "Sessions";
pub const ACTIONS: &str = "Actions";
pub const REPOS: &str = "Repos";
pub const FINDING_FILES: &str = "Finding files…";
pub const FILE_GONE: &str = "This file is gone";
pub const WAITING_FOR_TAKOD: &str = "Waiting for takod…";
pub const OPEN_A_SESSION_FIRST: &str = "Open a session first";
pub const NO_ARM_IS_RUNNING: &str = "No arm is running";
pub const OPEN_A_FILE_FIRST: &str = "Open a file first";
pub const ONLY_IN_A_RUST_FILE: &str = "Only in a Rust file";
pub const ONLY_WHERE_TAKO_LISTS_SYMBOLS: &str = "Only in a Rust, TypeScript, or JavaScript file";
pub const NOTHING_TO_FOLD: &str = "Nothing to fold here";
pub const NOTHING_TO_UNFOLD: &str = "Nothing to unfold here";
pub const NO_RENAME_TO_UNDO: &str = "No rename to undo";
pub const NO_LANGUAGE_SERVER_IS_RUNNING: &str = "No language server is running";
pub const COMPLETION_IS_OFF: &str = "Completion is off";
pub const NO_ARM_OFFERS_IT: &str = "No arm offers it";
pub const PAGES: &str = "Pages";
pub const COMMAND_PALETTE: &str = "Command palette";
pub const PALETTE_PLACEHOLDER: &str = "Search, or type a new task…";
pub const MOVE_HINT: &str = "↑↓ move";
pub const OPEN_HINT: &str = "↵ open";
pub const RUN_HINT: &str = "↵ run";
pub const START_HINT: &str = "↵ start";
pub const SAVE_HINT: &str = "↵ save";
pub const USE_YOUR_PROMPT_HINT: &str = "↵ use your prompt";
pub const TRY_AGAIN_HINT: &str = "↵ try again";
pub const ESC_CANCEL_HINT: &str = "esc cancel";
pub const RENAME: &str = "Rename";
pub const PICK_HINT: &str = "↵ pick";
pub const BACK_HINT: &str = "Esc back";
pub const TAB_TO_CHANGE: &str = "Tab to change";
pub const CHANGE_SHORTCUT: &str = "Change shortcut";

pub fn more_lines_have_hidden_characters(more: usize) -> String {
    match more {
        1 => "1 more line has hidden characters".to_string(),
        _ => format!("{more} more lines have hidden characters"),
    }
}

pub fn title_not_saved(error: &CallError) -> String {
    format!("tako couldn't save the title:\n{error}")
}

pub fn now_opens_tako(shortcut: &impl fmt::Display) -> String {
    format!("{shortcut} now opens tako.")
}

pub fn another_app_uses(shortcut: &impl fmt::Display) -> String {
    format!("Another app uses {shortcut}.")
}

pub fn macos_refused(shortcut: &impl fmt::Display) -> String {
    format!("macOS refused {shortcut}.")
}

pub const FOLDERS_PLACEHOLDER: &str = "Search your folders…";
pub const WHAT_ARE_WE_WORKING_ON: &str = "What are we working on?";
pub const NO_FOLDER_YET: &str =
    "This session has no folder yet. Pick one here or in the top bar. Your text stays.";
pub const NO_FOLDERS_YET: &str = "This session has no folders yet.";
pub const FIND_A_FOLDER: &str = "Find a folder…";
pub const CHOOSE_ANOTHER_FOLDER: &str = "Choose another folder…";
pub const CHOOSE_ANOTHER_FOLDER_KEYS: &str = "⌘O";
pub const ENTER_KEY: &str = "↵";
pub const RELATED: &str = "Related";
pub const PICK_A_FOLDER: &str = "Pick a folder";
pub const NEW_SESSION: &str = "New session";
pub const NEW_SESSION_KEYS: &str = "⌘N";
pub const SEARCH_SESSIONS: &str = "Search sessions";
pub const NO_SESSION_MATCHES: &str = "No session matches";
pub const YOU: &str = "You";
pub const WAITS_FOR_THE_LIMIT: &str = "Waits for the limit";
pub const MODE_PREFIX: &str = "Mode: ";
pub const MODE_SET_BY_AGENT: &str = "Mode set by the agent";
pub const SWITCHES_AFTER_TURN: &str = "Switches after this turn";
pub const MODE_NOT_SWITCHED: &str = "Can't switch to the new mode";
pub const MODEL_SET_BY_AGENT: &str = "Model set by the agent";
pub const AGENTS_DEFAULT: &str = "The agent's default";
pub const AGENTS_DEFAULT_MODEL: &str = "The agent's default model";
pub const AGENT_HEADING: &str = "Agent";
pub const MODEL_HEADING: &str = "Model";
pub const EFFORT_HEADING: &str = "Effort";
pub const NEW_ARMS_USE_THIS_MODEL: &str = "New arms use this model. Running arms keep theirs.";
pub const CLEAR_SESSION_MODEL: &str = "Clear the session's model";
pub const STOP: &str = "Stop";
pub const STOP_ALL: &str = "Stop all";
pub const STOPPING: &str = "Stopping…";
pub const START_AGAIN: &str = "Start again";
pub const STARTING_AGAIN: &str = "Starting again…";
pub const SAME_WORKTREE_AND_MODEL: &str = "Same worktree, same model.";
pub const SAME_MODEL: &str = "Same model.";
pub const NEW_WORKTREE_AND_SAME_MODEL: &str = "New worktree, same model.";
pub const EMPTY_TRANSCRIPT: &str =
    "takod restarted, so this transcript is empty. Start again loads it from the agent.";
pub const TURN_FAILED: &str = "The turn failed.";
pub const ADD_FOLDER: &str = "+ Folder";
pub const ERROR_GONE: &str = "This error is gone. tako can't write the message for it.";
pub const ASK_SUBTITLE: &str = "tako wrote the first message from the error. Read it, add what you know, then send. Nothing is sent yet.";
pub const NOTES_PLACEHOLDER: &str = "Add what you know here…";
pub const ADD_FOLDER_PROMPT: &str = "Add to the session";
pub const ATTACH: &str = "Attach";
pub const CANT_ATTACH: &str = "This agent can't open in a terminal";

pub fn more_terminals(hidden: usize) -> String {
    format!("{hidden} more {CHEVRON}")
}

pub fn closing_stops(program: &str) -> String {
    format!("{program} still runs in it. Closing the terminal stops it.")
}

pub fn new_terminal_in(folder: &str) -> String {
    format!("New terminal in {folder}")
}

pub fn short_exit(exit: TerminalExit) -> String {
    match exit {
        TerminalExit::Code(code) => format!("exit {code}"),
        TerminalExit::Signal(signal) => format!("signal {signal}"),
    }
}

pub fn shell_ended(exit: TerminalExit) -> String {
    match exit {
        TerminalExit::Code(code) => format!("This shell ended with code {code}."),
        TerminalExit::Signal(signal) => format!("Signal {signal} ended this shell."),
    }
}

pub fn cli_ended(exit: TerminalExit, agent: &str, arm: &ArmId) -> String {
    let ended = match exit {
        TerminalExit::Code(code) => format!("{agent}'s CLI ended with code {code}."),
        TerminalExit::Signal(signal) => format!("Signal {signal} ended {agent}'s CLI."),
    };
    format!("{ended} {arm} is back in tako.")
}

pub fn close_the_cli_of(arm: &ArmId) -> String {
    format!("Close {arm}'s CLI?")
}

pub fn closing_stops_the_cli(agent: &str, arm: &ArmId) -> String {
    format!("Closing stops {agent}. Then {arm} comes back to tako.")
}

pub fn restart_ends_the_cli_of(arm: &ArmId) -> String {
    format!("{arm}'s CLI will end. Arms that work in tako finish first.")
}

pub fn takod_crashed(ended: &[Option<&ArmId>]) -> String {
    let what_ended = match ended {
        [Some(arm)] => format!("{arm}'s CLI"),
        [None] => "Your shell in this session".to_string(),
        shells if shells.iter().all(Option::is_none) => {
            format!("Your {} shells in this session", shells.len())
        }
        terminals => format!("Your {} terminals in this session", terminals.len()),
    };
    format!("takod crashed and started again. {what_ended} ended.")
}

pub fn paste_lines(lines: usize) -> String {
    match lines {
        1 => "Paste 1 line?".to_string(),
        lines => format!("Paste {lines} lines?"),
    }
}

pub fn what_a_link_does(link: &Link) -> &'static str {
    if !link.opens {
        "tako only opens web and mail links"
    } else if link.address.starts_with("mailto:") {
        "⌘ click opens it in your mail app"
    } else {
        "⌘ click opens it in your browser"
    }
}

pub fn what_a_click_does(address: &Address) -> &'static str {
    if !address.opens {
        "tako only opens web and mail links"
    } else if address.text.starts_with("mailto:") {
        "Click opens it in your mail app"
    } else {
        "Click opens it in your browser"
    }
}

pub fn more_characters(left_out: usize) -> String {
    let characters = with_commas(left_out);
    match left_out {
        1 => "and 1 more character".to_string(),
        _ => format!("and {characters} more characters"),
    }
}

pub fn program_copied(program: Option<&str>, lines: usize) -> String {
    let program = program.unwrap_or("A program");
    let lines = match lines {
        0 | 1 => "1 line".to_string(),
        lines => format!(
            "{} lines",
            thousands(u32::try_from(lines).unwrap_or(u32::MAX))
        ),
    };
    format!("{program} copied {lines} to your clipboard")
}

pub fn added_lines(lines: u32) -> String {
    format!("+{}", thousands(lines))
}

pub fn removed_lines(lines: u32) -> String {
    format!("−{}", thousands(lines))
}

pub fn story_heading(number: usize, section: Section) -> String {
    let name = match section {
        Section::Why => "WHY",
        Section::MainChange => "MAIN CHANGE",
        Section::SideEffects => "SIDE EFFECTS",
    };
    format!("{number}  {name}")
}

pub fn arm_is_on_it(arm: &ArmId) -> String {
    format!("{arm} is on it")
}

pub fn no_text(reason: NoText) -> &'static str {
    match reason {
        NoText::Binary => "Binary file",
        NoText::TooBig => TOO_BIG,
        NoText::Submodule => "Submodule. Its files are in a repo of their own.",
        NoText::Filtered => "Not shown. A git filter, like Git LFS, changes this file.",
    }
}

pub fn no_lines(old_path: Option<&str>, modes: Option<&Modes>, why: Option<NoLines>) -> String {
    let renamed = old_path.map(|path| format!("Renamed from {}.", visible(path)));
    let mode = modes.map(|modes| format!("Mode changed from {} to {}.", modes.old, modes.new));
    let lines = match why {
        None => "No lines changed.",
        Some(NoLines::NotUtf8) => "The file isn't UTF-8 text.",
        Some(NoLines::LineEndings) => "Only the line endings changed.",
    };
    [renamed, mode, Some(lines.to_string())]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn too_many_files(changed: u32, listed: u32) -> String {
    format!(
        "{} files changed. tako lists the first {}.",
        thousands(changed),
        thousands(listed)
    )
}

pub fn listed(names: &[impl AsRef<str>]) -> String {
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    match names.as_slice() {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        names => names.concat(),
    }
}

pub const EVERYWHERE: &str = "Everywhere";

pub fn in_repo(name: &str) -> String {
    format!("In {name}")
}

pub fn all_of(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [name] => name.clone(),
        [one, other] => format!("{one} and {other}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    }
}

pub fn more_lines(hidden: usize) -> String {
    let noun = if hidden == 1 { "line" } else { "lines" };
    format!("{} more {noun}", with_commas(hidden))
}

pub fn with_commas(count: usize) -> String {
    thousands(u32::try_from(count).unwrap_or(u32::MAX))
}

pub fn thousands(number: u32) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

pub fn chip_state(arm: &SessionArm, stopping: bool, agent: &str, zone: &TimeZone) -> String {
    if stopping && arm.state == ArmState::Running {
        return STOPPING.to_string();
    }
    if let Some(pause) = shown_pause(arm) {
        return paused(pause, agent, zone);
    }
    match arm.state {
        ArmState::Failed => "Failed".to_string(),
        ArmState::Stopped if arm.comes_back_with_a_prompt() => "Ready".to_string(),
        ArmState::Stopped => "Stopped".to_string(),
        ArmState::Attached => format!("Open in {agent}'s CLI"),
        ArmState::Running => {
            let doing = match &arm.waits_for {
                _ if arm.waits_for_fetch => getting_an_agent::GETTING_READY.to_string(),
                Some(writer) => waits_for(writer),
                None if arm.in_turn => "Working".to_string(),
                None => "Ready".to_string(),
            };
            match arm.config {
                ArmConfig::On => doing,
                ArmConfig::Off | ArmConfig::OnAtNextStart => format!("{doing}, {CONFIG_OFF}"),
            }
        }
    }
}

pub fn waits_for(writer: &ArmId) -> String {
    format!("Waits for {writer}")
}

pub fn would_change_the_same_files(writer: &ArmId, waiting: &ArmId) -> String {
    format!("{writer} and {waiting} would change the same files. Arms that only read go on.")
}

pub fn writes_in_your_folder(writes: &WritesInYourFolderUpdate) -> String {
    let WritesInYourFolderUpdate { arm, folder } = writes;
    let name = visible(&folder.file_name().unwrap_or_default().to_string_lossy());
    format!(
        "{arm} changes the files in {name} directly. There's no git, so tako keeps copies for undo."
    )
}

pub fn can_attach(arm: &SessionArm, agents: &[Agent]) -> bool {
    agents
        .iter()
        .find(|agent| agent.name == arm.agent)
        .is_none_or(|agent| agent.attach.is_some())
}

pub fn shown_pause(arm: &SessionArm) -> Option<&ArmPause> {
    let running = arm.state == ArmState::Running;
    arm.paused.as_ref().filter(|_| running)
}

pub fn paused(pause: &ArmPause, agent: &str, zone: &TimeZone) -> String {
    let resumes = pause
        .until
        .as_deref()
        .and_then(|until| until.parse::<Timestamp>().ok())
        .map(|until| hours_and_minutes(until, zone));
    match resumes {
        Some(time) => format!("Paused: {agent} limit. Resumes at {time}"),
        None => format!("Paused: {agent} limit. Tries again soon"),
    }
}

pub fn mode_note(arm: &SessionArm, outcome: Option<&ArmModeOutcome>) -> Option<String> {
    let outcome_note = outcome.and_then(|outcome| match outcome.outcome {
        ModeOutcome::AfterTurn if arm.in_turn => Some(SWITCHES_AFTER_TURN.to_string()),
        ModeOutcome::NotOffered | ModeOutcome::Failed => Some(
            outcome
                .reason
                .clone()
                .unwrap_or_else(|| MODE_NOT_SWITCHED.to_string()),
        ),
        ModeOutcome::SetByAgent => Some(MODE_SET_BY_AGENT.to_string()),
        ModeOutcome::Set | ModeOutcome::AfterTurn => None,
    });
    outcome_note.or_else(|| {
        arm.mode.as_ref().map(|mode| match mode.mode {
            Some(mode) => mode.name().to_string(),
            None => MODE_SET_BY_AGENT.to_string(),
        })
    })
}

pub fn doesnt_offer_it(agent: &str) -> String {
    format!("{agent} doesn't offer it")
}

pub fn mode_not_offered(agent: &str, mode: PermissionMode) -> String {
    format!("{agent} doesn't offer the mode {}.", mode.name())
}

pub fn keeps_mode(arm: &ArmId, mode: Option<PermissionMode>) -> String {
    match mode {
        Some(mode) => format!("{arm} keeps {}", mode.name()),
        None => format!("{arm} keeps its mode"),
    }
}

pub fn model_label(model: &ArmModel, agents: &[Agent]) -> String {
    let Some(id) = &model.model else {
        return MODEL_SET_BY_AGENT.to_string();
    };
    let name = model_name(agents, &model.agent, id).to_string();
    model_and_source(name, model.effort.clone(), model.from)
}

fn model_and_source(name: String, effort: Option<String>, from: Option<ModelSource>) -> String {
    let source = from.map(|from| match from {
        ModelSource::You => from.name().to_string(),
        ModelSource::Task => format!("for {}", from.name()),
        _ => format!("from {}", from.name()),
    });
    [Some(name), effort, source]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn model_button(
    setting: Option<&ModelSetting>,
    yours: bool,
    new_arm: Option<&str>,
    agents: &[Agent],
) -> String {
    let Some(setting) = setting else {
        return AGENTS_DEFAULT_MODEL.to_string();
    };
    let agent = setting.agent.as_deref();
    let head = setting
        .name
        .as_deref()
        .map(|id| model_name(agents, agent.or(new_arm).unwrap_or_default(), id))
        .or_else(|| Some(shown_name(agents, agent?)))
        .map(str::to_string)
        .unwrap_or_else(|| AGENTS_DEFAULT_MODEL.to_string());
    let tail = yours.then(|| ModelSource::You.name().to_string());
    [Some(head), setting.effort.clone(), tail]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn home_path(path: &Path, home: Option<&Path>) -> String {
    let in_home = home.and_then(|home| path.strip_prefix(home).ok());
    match in_home {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

pub fn cant_open(folder: &str, error: &CallError) -> String {
    match error {
        CallError::Rpc(error) if error.code == code::BAD_FOLDER => {
            format!("tako can't open {folder}: the folder is gone.")
        }
        error => format!("tako can't open {folder}: {error}"),
    }
}

pub fn cant_search_files(error: &str) -> String {
    format!("tako can't search files: {error}")
}

pub fn cant_read(folder: &str) -> String {
    format!("tako can't read {folder}")
}

pub fn searches_only_some_files(folder: &str) -> String {
    let limit = with_commas(MAX_FILES_PER_FOLDER);
    format!("{folder} has more than {limit} files, so tako searches only some of them")
}

pub fn files_in(folders: &[String]) -> String {
    format!("Files in {}", listed(folders))
}

pub fn new_session_with(task: &str) -> String {
    format!("{NEW_SESSION}: “{task}”")
}

pub fn folder_for(task: &str) -> String {
    format!("Folder for “{task}”")
}

pub fn no_folder_matches(query: &str) -> String {
    format!("No folder matches “{query}”")
}

pub fn how_long_ago(then: Timestamp, now: Timestamp, zone: &TimeZone) -> String {
    let day = |time: Timestamp| time.to_zoned_datetime(zone.clone()).date();
    let days = (day(now) - day(then)).get_days();
    match days {
        ..=0 => "today".to_string(),
        1 => "yesterday".to_string(),
        2..7 => format!("{days} days ago"),
        7..14 => "last week".to_string(),
        14..30 => format!("{} weeks ago", days / 7),
        30..60 => "last month".to_string(),
        60..365 => format!("{} months ago", days / 30),
        365..730 => "last year".to_string(),
        _ => format!("{} years ago", days / 365),
    }
}

pub fn your(page: &str) -> String {
    format!("{YOU}: {page}")
}

pub fn in_folder(folder: &str) -> String {
    format!("in {folder}")
}

pub fn go_to(page: &str) -> String {
    format!("Go to {page}")
}

pub fn agent_not_ready(agent: &str) -> String {
    format!("{agent} isn't ready.")
}

pub fn session_folders(names: &[String]) -> String {
    if names.is_empty() {
        scratch::HAS_NO_FOLDER.to_string()
    } else {
        format!("This session works in {}.", names.join(", "))
    }
}

pub fn new_session_folders(names: &[String]) -> String {
    if names.is_empty() {
        return scratch::HAS_NO_FOLDER.to_string();
    }
    format!(
        "This session opens in {}. Add more folders in the top bar.",
        names.join(", ")
    )
}

pub fn in_folders(names: &[String]) -> String {
    if names.is_empty() {
        return format!("in: {}", scratch::NO_FOLDER);
    }
    format!("in: {}", names.join(", "))
}

pub fn branch(name: &str) -> String {
    format!("⎇ {name}")
}

pub fn more_folders(count: usize) -> String {
    format!("+{count}")
}

pub fn stop_all_question(arms: usize) -> String {
    match arms {
        1 => "Stop 1 arm? Its work so far stays in its worktree.".to_string(),
        arms => format!("Stop {arms} arms? Their work so far stays in their worktrees."),
    }
}

pub fn composer_placeholder(arm: &ArmId) -> String {
    format!("Tell {arm} something…")
}

pub fn new_arm_note(agent: &str) -> String {
    format!("Starts a new {agent} arm")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Composer {
    Free,
    InTurn,
    InItsCli,
    WaitsForGo,
    Off(&'static str),
}

impl Composer {
    pub fn of(arm: &SessionArm) -> Composer {
        match arm.state {
            ArmState::Stopped if arm.comes_back_with_a_prompt() => Composer::Free,
            ArmState::Stopped => Composer::Off("This arm stopped. Pick + Arm to start a new one."),
            ArmState::Attached => Composer::InItsCli,
            ArmState::Running if arm.in_turn => Composer::InTurn,
            ArmState::Running | ArmState::Failed => Composer::Free,
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Composer::Free | Composer::InItsCli | Composer::WaitsForGo => "",
            Composer::InTurn => CANCEL_HINT,
            Composer::Off(reason) => reason,
        }
    }

    pub fn is_off(self) -> bool {
        matches!(self, Composer::Off(_))
    }

    pub fn is_read_only(self) -> bool {
        matches!(self, Composer::InItsCli | Composer::WaitsForGo)
    }

    pub fn can_send(self) -> bool {
        self == Composer::Free
    }
}

pub fn history_failed(error: &str) -> String {
    format!("Can't load the transcript: {error}")
}

pub fn turn_ended(stop_reason: &str) -> String {
    match stop_reason {
        "end_turn" => "Done".to_string(),
        "cancelled" => "Canceled".to_string(),
        "max_tokens" => "Stopped: the reply hit the token limit".to_string(),
        "max_turn_requests" => "Stopped: the turn hit the request limit".to_string(),
        "refusal" => "The agent refused".to_string(),
        other => format!("Stopped: {other}"),
    }
}

pub fn tool_status(status: ToolCallStatus) -> &'static str {
    match status {
        ToolCallStatus::InProgress => "◐",
        ToolCallStatus::Completed => "✓",
        ToolCallStatus::Failed => "✕",
        _ => "○",
    }
}

pub fn tool_location(location: &ToolCallLocation, worktree: &Path) -> String {
    match location.line {
        Some(line) => format!("{}:{line}", relative(&location.path, worktree)),
        None => relative(&location.path, worktree),
    }
}

pub fn changed_lines(added: usize, removed: usize) -> String {
    format!("+{added} −{removed}")
}

pub fn terminal(terminal: &str) -> String {
    format!("Terminal {terminal}")
}

pub fn secrets_removed(removed: u32) -> String {
    let secrets = if removed == 1 {
        "1 secret".to_string()
    } else {
        format!("{removed} secrets")
    };
    format!("✓ {secrets} removed before you see it")
}

pub fn log_title(lines: usize) -> String {
    format!("Log (last {}):", line_count(lines))
}

pub fn log_title_in_view(lines: usize, in_view: &RangeInclusive<usize>) -> String {
    let (first, last) = (in_view.start(), in_view.end());
    format!(
        "Log (last {}) · you see {first} to {last}",
        line_count(lines)
    )
}

pub fn earlier_lines(hidden: usize) -> String {
    let lines = if hidden == 1 { "line" } else { "lines" };
    format!("⋯ {hidden} earlier {lines}")
}

pub fn show_all_lines(lines: usize) -> String {
    format!("Show all {lines} lines ⌄")
}

pub fn show_last_lines(lines: usize) -> String {
    format!("Show the last {lines} lines ⌃")
}

pub fn line_count(lines: usize) -> String {
    let noun = if lines == 1 { "line" } else { "lines" };
    format!("{} {noun}", with_commas(lines))
}

pub fn changes_from(read_at: &str, names_a_repo: bool, zone: &TimeZone) -> String {
    let whose = if names_a_repo { "its" } else { "the" };
    let time = clock(read_at, zone);
    format!("You see {whose} changes from {time}.")
}

pub fn clock(at: &str, zone: &TimeZone) -> String {
    at.parse::<Timestamp>()
        .map_or_else(|_| at.to_string(), |time| hours_and_minutes(time, zone))
}

fn hours_and_minutes(time: Timestamp, zone: &TimeZone) -> String {
    time.to_zoned_datetime(zone.clone())
        .strftime("%H:%M")
        .to_string()
}

pub fn git_failed_in(repo: Option<&str>) -> String {
    match repo {
        Some(repo) => format!("git failed in {repo}."),
        None => "git failed.".to_string(),
    }
}

pub fn in_your_time(at: &str, zone: &TimeZone) -> String {
    at.parse::<Timestamp>().map_or_else(
        |_| at.to_string(),
        |at| {
            at.to_zoned_datetime(zone.clone())
                .strftime("%Y-%m-%dT%H:%M:%S%:z")
                .to_string()
        },
    )
}

pub fn gone(is_plain: bool) -> &'static str {
    if is_plain {
        plain_folder::FOLDER_GONE
    } else {
        WORKTREE_GONE
    }
}

pub fn arm_has_failed(arm: &ArmId) -> String {
    format!("{arm} failed")
}

pub fn arm_is_starting(arm: &ArmId) -> String {
    format!("{arm} starting")
}

pub fn how_it_starts(arm: &ArmId, starting: Starting) -> String {
    let (what_stays, then) = match starting.place {
        StartsIn::ItsWorktree => (SAME_WORKTREE_AND_MODEL, "goes on with the turn that failed"),
        StartsIn::YourFolder => (SAME_MODEL, "goes on with the turn that failed"),
        StartsIn::ANewWorktree => (NEW_WORKTREE_AND_SAME_MODEL, "gets your prompt"),
    };
    if starting.goes_on {
        format!("{what_stays} Then {arm} {then}.")
    } else {
        what_stays.to_string()
    }
}

pub fn cant_start_again(reason: &str) -> String {
    format!("Can't start again. {reason}")
}

pub fn still_runs(arm: &ArmId) -> String {
    format!("{arm} still runs. Write to it to go on.")
}

pub fn new_agent_session(arm: &ArmId) -> String {
    format!("{arm} started a new agent session. It doesn't know what's above.")
}

pub fn arm_failed(failure: &ArmFailed) -> String {
    let stderr = failure.stderr.trim();
    if stderr.is_empty() {
        failure.message.clone()
    } else {
        format!("{}\n{stderr}", failure.message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptQuestion {
    pub title: String,
    pub subject: Option<String>,
    pub counts: Counts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counts {
    Files(usize),
    Lines,
}

pub fn prompt_question(
    arm: &ArmId,
    agent: &str,
    tool_call: &Value,
    worktree: &Path,
) -> PromptQuestion {
    let asker = format!("{arm} ({agent})");
    match (
        prompt_action(tool_call, worktree),
        text_at(tool_call, "/title"),
    ) {
        (Some(action), _) => PromptQuestion {
            title: format!("{asker} wants to {}", action.verb),
            subject: Some(action.subject),
            counts: action.counts,
        },
        (None, Some(title)) => PromptQuestion {
            title: format!("{asker} asks"),
            subject: Some(visible_lines(title)),
            counts: Counts::Lines,
        },
        (None, None) => PromptQuestion {
            title: format!("{asker} asks for permission"),
            subject: None,
            counts: Counts::Lines,
        },
    }
}

pub fn prompt_waits(arm: &ArmId) -> String {
    format!("{arm} waits until you answer.")
}

pub fn scroll_to_see_all(counts: Counts, lines: usize) -> String {
    match counts {
        Counts::Files(files) => format!("Scroll to see all {files} files."),
        Counts::Lines => format!("Scroll to see all {lines} lines."),
    }
}

pub fn prompt_mode(mode: PermissionMode) -> String {
    format!("{} mode", mode.name())
}

pub fn prompt_meta(arm: &ArmId, tool_call: &Value) -> String {
    match text_at(tool_call, "/kind") {
        Some("execute") => format!("{arm} asks to run a command"),
        Some("fetch") => format!("{arm} asks to fetch a page"),
        Some(kind @ ("read" | "edit" | "delete" | "move")) => {
            match several_files(kind, paths_of(tool_call).len()) {
                Some(action) => format!("{arm} asks to {action}"),
                None => format!("{arm} asks to {kind} a file"),
            }
        }
        _ => format!("{arm} asks for permission"),
    }
}

pub fn hidden_characters_in(name_of_the_text: &str, text: &str) -> Option<String> {
    let shown = visible(text);
    (shown != text).then(|| format!("This {name_of_the_text} has hidden characters: {shown}"))
}

pub fn hidden_characters_in_lines(name_of_the_text: &str, text: &str) -> Option<String> {
    let changed = text.lines().filter_map(|line| {
        let shown = visible(line);
        (shown != line).then_some(shown)
    });
    let changed: Vec<String> = changed.collect();
    let shown = changed.join("\n");
    (!changed.is_empty()).then(|| format!("This {name_of_the_text} has hidden characters: {shown}"))
}

pub fn no_one_time_yes(agent: &str) -> String {
    format!("{agent} offers no one-time yes here")
}

pub fn no_changed_files_means(own: RepoOrFolder) -> String {
    let own = own.word();
    format!("When an arm changes a file, it shows here with its {own}.")
}

pub fn repo_scope(folder: &Path, own: RepoOrFolder) -> String {
    let scope = match own {
        RepoOrFolder::Repo => "Repo",
        RepoOrFolder::Folder => "Folder",
    };
    match folder.file_name() {
        Some(name) => format!("{scope}: {}", name.to_string_lossy()),
        None => scope.to_string(),
    }
}

pub fn scope_hint(scope: RuleScope, own: RepoOrFolder) -> &'static str {
    match (scope, own) {
        (RuleScope::Repo, RepoOrFolder::Repo) => "This repo only, in .tako",
        (RuleScope::Repo, RepoOrFolder::Folder) => "This folder only, in .tako",
        _ => "Every repo, in ~/.tako",
    }
}

struct PromptAction {
    verb: String,
    subject: String,
    counts: Counts,
}

fn prompt_action(tool_call: &Value, worktree: &Path) -> Option<PromptAction> {
    let one_text = |verb: &str, text: &str| PromptAction {
        verb: verb.to_string(),
        subject: visible_lines(text),
        counts: Counts::Lines,
    };
    match text_at(tool_call, "/kind")? {
        "execute" => command_of(tool_call).map(|command| one_text("run", &command)),
        "fetch" => text_at(tool_call, "/rawInput/url").map(|url| one_text("fetch", url)),
        kind @ ("read" | "edit" | "delete" | "move") => {
            files_action(kind, &paths_of(tool_call), worktree)
        }
        _ => None,
    }
}

fn files_action(kind: &str, paths: &[&str], worktree: &Path) -> Option<PromptAction> {
    if paths.is_empty() {
        return None;
    }
    let shown: Vec<String> = paths
        .iter()
        .map(|path| visible(&path_in_a_prompt(path, worktree)))
        .collect();
    let counts = if paths.len() == 1 || kind == "move" {
        Counts::Lines
    } else {
        Counts::Files(paths.len())
    };
    Some(PromptAction {
        verb: several_files(kind, paths.len()).unwrap_or_else(|| kind.to_string()),
        subject: shown.join("\n"),
        counts,
    })
}

fn several_files(kind: &str, files: usize) -> Option<String> {
    match (kind, files) {
        (_, 0 | 1) => None,
        ("move", _) => Some("move files".to_string()),
        _ => Some(format!("{kind} {files} files")),
    }
}

fn paths_of(tool_call: &Value) -> Vec<&str> {
    let locations = tool_call.pointer("/locations").and_then(Value::as_array);
    let mut seen = BTreeSet::new();
    locations
        .into_iter()
        .flatten()
        .filter_map(|location| text_at(location, "/path"))
        .filter(|path| seen.insert(*path))
        .collect()
}

fn path_in_a_prompt(path: &str, worktree: &Path) -> String {
    let shown = relative(Path::new(path), worktree);
    if shown.is_empty() {
        path.to_string()
    } else {
        shown
    }
}

fn command_of(tool_call: &Value) -> Option<String> {
    match tool_call.pointer("/rawInput/command")? {
        Value::String(line) => Some(line.clone()),
        Value::Array(words) => words
            .iter()
            .map(Value::as_str)
            .collect::<Option<Vec<_>>>()
            .map(|words| words.join(" ")),
        _ => None,
    }
}

fn text_at<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer).and_then(Value::as_str)
}

pub fn relative(path: &Path, worktree: &Path) -> String {
    path.strip_prefix(worktree)
        .unwrap_or(path)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use tako_protocol::agent::AgentCli;
    use tako_protocol::storage::RepoId;

    use super::*;

    const CLAUDE_CODE: &str = "Claude Code";
    const WORKTREE: &str = "/Users/example/.tako/worktrees/api/claude-code-1";

    #[test]
    fn a_plain_folder_is_never_called_a_repo() {
        let texts = |own| {
            [
                repo_scope(Path::new("/Users/example/course"), own),
                scope_hint(RuleScope::Repo, own).to_string(),
                no_changed_files_means(own),
            ]
        };
        assert_eq!(
            texts(RepoOrFolder::Repo),
            [
                "Repo: course",
                "This repo only, in .tako",
                "When an arm changes a file, it shows here with its repo.",
            ]
        );
        assert_eq!(
            texts(RepoOrFolder::Folder),
            [
                "Folder: course",
                "This folder only, in .tako",
                "When an arm changes a file, it shows here with its folder.",
            ]
        );
    }

    #[test]
    fn a_copy_names_the_program_and_counts_the_lines() {
        assert_eq!(
            program_copied(Some("vim"), 1),
            "vim copied 1 line to your clipboard"
        );
        assert_eq!(
            program_copied(None, 1_200),
            "A program copied 1,200 lines to your clipboard"
        );
        assert_eq!(more_characters(1_200), "and 1,200 more characters");
    }

    fn arm(state: ArmState, in_turn: bool) -> SessionArm {
        SessionArm {
            arm: ArmId("claude-code-1".to_string()),
            agent: "claude-code".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: Some(PathBuf::from(WORKTREE)),
            branch: Some("tako/api/claude-code-1".to_string()),
            your_folder: None,
            state,
            mode: None,
            model: None,
            paused: None,
            in_turn,
            waits_for: None,
            waits_for_fetch: false,
            failure: None,
            goes_on: false,
            has_agent_session: state != ArmState::Stopped,
            prompt_waits: false,
            config: ArmConfig::On,
            usage: None,
        }
    }

    fn agent_that_attaches(attach: bool) -> Agent {
        Agent {
            name: "claude-code".to_string(),
            shown_name: CLAUDE_CODE.to_string(),
            source: tako_protocol::agent::AgentSource::Shipped,
            state: tako_protocol::agent::AgentState::Ready,
            reason: None,
            version: None,
            modes: Vec::new(),
            models: Vec::new(),
            model_names: BTreeMap::new(),
            grayed_out_models: Vec::new(),
            efforts: Vec::new(),
            attach: attach.then(|| AgentCli {
                command: "claude".to_string(),
                on_path: true,
                note: None,
            }),
            hides_tools: Vec::new(),
            has_sandbox: false,
            details: None,
            copy: None,
            update: None,
            is_signed_out: false,
            can_sign_in: false,
            copy_bytes: None,
        }
    }

    fn claude_code() -> Agent {
        agent_that_attaches(true)
    }

    fn failure(stderr: &str) -> ArmFailed {
        ArmFailed {
            arm: ArmId("claude-code-1".to_string()),
            code: -32603,
            message: "The agent quit.".to_string(),
            stderr: stderr.to_string(),
            at: "2026-12-21T09:42:00Z".to_string(),
        }
    }

    fn state(arm: &SessionArm) -> String {
        chip_state(arm, false, CLAUDE_CODE, &TimeZone::UTC)
    }

    fn paused_arm(until: Option<&str>) -> SessionArm {
        SessionArm {
            paused: Some(ArmPause {
                agent: "claude-code".to_string(),
                until: until.map(str::to_string),
            }),
            ..arm(ArmState::Running, true)
        }
    }

    #[test]
    fn the_chip_says_what_the_arm_is_doing() {
        assert_eq!(state(&arm(ArmState::Running, true)), "Working");
        assert_eq!(state(&arm(ArmState::Running, false)), "Ready");
        assert_eq!(state(&arm(ArmState::Failed, false)), "Failed");
        assert_eq!(state(&arm(ArmState::Stopped, false)), "Stopped");
        assert_eq!(
            state(&arm(ArmState::Attached, false)),
            "Open in Claude Code's CLI"
        );
    }

    #[test]
    fn a_stopped_arm_that_still_has_its_agent_session_takes_a_prompt() {
        let mut back_from_its_cli = arm(ArmState::Stopped, false);
        back_from_its_cli.has_agent_session = true;
        assert_eq!(state(&back_from_its_cli), "Ready");
        assert_eq!(Composer::of(&back_from_its_cli), Composer::Free);
    }

    #[test]
    fn a_stopping_arm_says_so_until_it_stops() {
        let stopping = |arm: &SessionArm| chip_state(arm, true, CLAUDE_CODE, &TimeZone::UTC);
        assert_eq!(stopping(&paused_arm(None)), "Stopping…");
        assert_eq!(stopping(&arm(ArmState::Stopped, false)), "Stopped");
    }

    #[test]
    fn stop_all_asks_with_the_number_of_arms() {
        assert_eq!(
            stop_all_question(3),
            "Stop 3 arms? Their work so far stays in their worktrees."
        );
        assert_eq!(
            stop_all_question(1),
            "Stop 1 arm? Its work so far stays in its worktree."
        );
    }

    #[test]
    fn a_paused_arm_says_when_it_resumes_in_your_time() {
        let arm = paused_arm(Some("2026-12-20T13:00:00Z"));
        assert_eq!(state(&arm), "Paused: Claude Code limit. Resumes at 13:00");
        let one_hour_east = TimeZone::fixed(jiff::tz::offset(1));
        assert_eq!(
            chip_state(&arm, false, CLAUDE_CODE, &one_hour_east),
            "Paused: Claude Code limit. Resumes at 14:00"
        );
    }

    #[test]
    fn a_pause_with_no_time_tries_again_soon() {
        assert_eq!(
            state(&paused_arm(None)),
            "Paused: Claude Code limit. Tries again soon"
        );
        assert_eq!(
            state(&paused_arm(Some("soon"))),
            "Paused: Claude Code limit. Tries again soon"
        );
    }

    fn with_mode(mode: Option<PermissionMode>, in_turn: bool) -> SessionArm {
        SessionArm {
            mode: Some(tako_protocol::mode::ArmMode {
                arm: ArmId("claude-code-1".to_string()),
                mode,
                grayed_out: Vec::new(),
                reason: None,
                deny_warning: None,
            }),
            ..arm(ArmState::Running, in_turn)
        }
    }

    fn outcome(outcome: ModeOutcome, reason: Option<&str>) -> ArmModeOutcome {
        ArmModeOutcome {
            arm: ArmId("claude-code-1".to_string()),
            outcome,
            reason: reason.map(str::to_string),
        }
    }

    #[test]
    fn the_chip_shows_the_arms_mode() {
        let ask = with_mode(Some(PermissionMode::Ask), false);
        assert_eq!(mode_note(&ask, None).as_deref(), Some("Ask"));
        let by_agent = with_mode(None, false);
        assert_eq!(
            mode_note(&by_agent, None).as_deref(),
            Some("Mode set by the agent")
        );
        assert_eq!(mode_note(&arm(ArmState::Running, false), None), None);
    }

    #[test]
    fn the_chip_shows_each_outcome_of_a_mode_change() {
        let working = with_mode(Some(PermissionMode::Ask), true);
        let ready = with_mode(Some(PermissionMode::Ask), false);
        let after_turn = outcome(ModeOutcome::AfterTurn, None);
        assert_eq!(
            mode_note(&working, Some(&after_turn)).as_deref(),
            Some("Switches after this turn")
        );
        assert_eq!(mode_note(&ready, Some(&after_turn)).as_deref(), Some("Ask"));
        let refused = outcome(
            ModeOutcome::NotOffered,
            Some("Codex doesn't offer the mode Full access."),
        );
        assert_eq!(
            mode_note(&ready, Some(&refused)).as_deref(),
            Some("Codex doesn't offer the mode Full access.")
        );
        let failed = outcome(ModeOutcome::Failed, None);
        assert_eq!(
            mode_note(&ready, Some(&failed)).as_deref(),
            Some("Can't switch to the new mode")
        );
        let by_agent = outcome(ModeOutcome::SetByAgent, None);
        assert_eq!(
            mode_note(&ready, Some(&by_agent)).as_deref(),
            Some("Mode set by the agent")
        );
        let set = outcome(ModeOutcome::Set, None);
        assert_eq!(mode_note(&ready, Some(&set)).as_deref(), Some("Ask"));
    }

    fn arm_model(model: Option<&str>, effort: Option<&str>, from: Option<ModelSource>) -> ArmModel {
        ArmModel {
            arm: ArmId("claude-code-1".to_string()),
            agent: "claude-code".to_string(),
            model: model.map(str::to_string),
            effort: effort.map(str::to_string),
            from,
            reason: None,
            grayed_out: Vec::new(),
        }
    }

    #[test]
    fn the_model_label_says_the_model_the_effort_and_where_they_came_from() {
        let cases = [
            (
                arm_model(Some("sonnet"), Some("low"), Some(ModelSource::Session)),
                "sonnet · low · from the session",
            ),
            (
                arm_model(Some("sonnet"), Some("low"), Some(ModelSource::You)),
                "sonnet · low · your default",
            ),
            (
                arm_model(Some("sonnet"), None, Some(ModelSource::Arm)),
                "sonnet · from the arm",
            ),
            (
                arm_model(Some("sonnet"), Some("high"), None),
                "sonnet · high",
            ),
            (
                arm_model(None, Some("high"), Some(ModelSource::Session)),
                "Model set by the agent",
            ),
        ];
        for (model, label) in cases {
            assert_eq!(model_label(&model, &[]), label);
        }
    }

    #[test]
    fn the_model_button_shows_the_setting_and_marks_your_default() {
        let setting = |agent: &str, name: Option<&str>, effort: Option<&str>| ModelSetting {
            agent: Some(agent.to_string()),
            name: name.map(str::to_string),
            effort: effort.map(str::to_string),
        };
        assert_eq!(
            model_button(None, false, None, &[]),
            "The agent's default model"
        );
        assert_eq!(
            model_button(
                Some(&setting("claude-code", Some("sonnet"), Some("medium"))),
                false,
                None,
                &[claude_code()]
            ),
            "sonnet · medium"
        );
        assert_eq!(
            model_button(
                Some(&setting("claude-code", None, None)),
                true,
                None,
                &[claude_code()]
            ),
            "Claude Code · your default"
        );
        assert_eq!(
            model_button(
                Some(&setting("mine", None, None)),
                false,
                None,
                &[claude_code()]
            ),
            "mine"
        );
    }

    fn with_model_names() -> [Agent; 1] {
        let names = [("sonnet".to_string(), "Sonnet 5.5".to_string())];
        [Agent {
            model_names: BTreeMap::from(names),
            ..claude_code()
        }]
    }

    #[test]
    fn the_model_button_shows_the_models_name() {
        let sonnet = |agent: Option<&str>| ModelSetting {
            agent: agent.map(str::to_string),
            name: Some("sonnet".to_string()),
            effort: Some("medium".to_string()),
        };
        let agents = with_model_names();
        let claude = Some("claude-code");
        assert_eq!(
            model_button(Some(&sonnet(claude)), false, None, &agents),
            "Sonnet 5.5 · medium"
        );
        assert_eq!(
            model_button(Some(&sonnet(None)), false, claude, &agents),
            "Sonnet 5.5 · medium"
        );
        assert_eq!(
            model_button(Some(&sonnet(None)), false, Some("codex"), &agents),
            "sonnet · medium"
        );
    }

    #[test]
    fn the_model_label_shows_the_models_name() {
        let model = ArmModel {
            arm: ArmId("claude-code-1".to_string()),
            agent: "claude-code".to_string(),
            model: Some("sonnet".to_string()),
            effort: Some("low".to_string()),
            from: Some(ModelSource::Session),
            reason: None,
            grayed_out: Vec::new(),
        };
        assert_eq!(
            model_label(&model, &with_model_names()),
            "Sonnet 5.5 · low · from the session"
        );
    }

    #[test]
    fn the_composer_sends_only_to_a_free_arm() {
        let free = Composer::of(&arm(ArmState::Running, false));
        let in_turn = Composer::of(&arm(ArmState::Running, true));
        let stopped = Composer::of(&arm(ArmState::Stopped, false));
        let attached = Composer::of(&arm(ArmState::Attached, false));
        assert!(free.can_send());
        assert!(!in_turn.can_send() && !in_turn.is_off() && !in_turn.is_read_only());
        assert_eq!(in_turn.note(), CANCEL_HINT);
        assert!(!stopped.can_send() && stopped.is_off());
        assert!(!attached.can_send() && attached.is_read_only() && !attached.is_off());
        assert_eq!(attached.note(), "");
    }

    #[test]
    fn each_stop_reason_has_its_own_text() {
        assert_eq!(turn_ended("end_turn"), "Done");
        assert_eq!(turn_ended("cancelled"), "Canceled");
        assert_eq!(turn_ended("from_the_future"), "Stopped: from_the_future");
    }

    #[test]
    fn locations_show_relative_to_the_worktree() {
        let worktree = PathBuf::from(WORKTREE);
        let inside = ToolCallLocation::new(worktree.join("src/net.ts")).line(12);
        let outside = ToolCallLocation::new("/etc/hosts");
        assert_eq!(tool_location(&inside, &worktree), "src/net.ts:12");
        assert_eq!(tool_location(&outside, &worktree), "/etc/hosts");
    }

    #[test]
    fn a_number_has_a_comma_every_three_digits() {
        let numbers = [0, 58, 999, 1_000, 12_503, 1_234_567];
        assert_eq!(
            numbers.map(thousands),
            ["0", "58", "999", "1,000", "12,503", "1,234,567"]
        );
        assert_eq!(added_lines(12_480), "+12,480");
    }

    #[test]
    fn a_file_with_no_changed_lines_says_what_changed() {
        let modes = Modes {
            old: "644".to_string(),
            new: "755".to_string(),
        };
        assert_eq!(
            no_lines(Some("src/sync/wait.ts"), None, None),
            "Renamed from src/sync/wait.ts. No lines changed."
        );
        assert_eq!(
            no_lines(None, Some(&modes), None),
            "Mode changed from 644 to 755. No lines changed."
        );
        assert_eq!(
            no_lines(Some("a.sh"), Some(&modes), None),
            "Renamed from a.sh. Mode changed from 644 to 755. No lines changed."
        );
        assert_eq!(
            no_lines(Some("pt-old.txt"), None, Some(NoLines::NotUtf8)),
            "Renamed from pt-old.txt. The file isn't UTF-8 text."
        );
        assert_eq!(
            no_lines(None, Some(&modes), Some(NoLines::LineEndings)),
            "Mode changed from 644 to 755. Only the line endings changed."
        );
    }

    #[test]
    fn a_diff_shows_its_path_and_line_counts() {
        let worktree = Path::new(WORKTREE);
        let path = worktree.join("src/sync/client.ts");
        assert_eq!(relative(&path, worktree), "src/sync/client.ts");
        assert_eq!(changed_lines(9, 2), "+9 −2");
    }

    #[test]
    fn a_prompt_names_the_arm_the_agent_and_what_it_asks_for() {
        let arm = ArmId("claude-code-1".to_string());
        let question =
            |tool_call: Value| prompt_question(&arm, CLAUDE_CODE, &tool_call, Path::new(WORKTREE));
        let asked = |title: &str, subject: Option<&str>| PromptQuestion {
            title: format!("claude-code-1 (Claude Code) {title}"),
            subject: subject.map(str::to_string),
            counts: Counts::Lines,
        };
        assert_eq!(
            question(
                serde_json::json!({"kind": "execute", "rawInput": {"command": "pnpm test sync"}})
            ),
            asked("wants to run", Some("pnpm test sync"))
        );
        assert_eq!(
            question(
                serde_json::json!({"kind": "execute", "rawInput": {"command": ["git", "push"]}})
            ),
            asked("wants to run", Some("git push"))
        );
        assert_eq!(
            question(serde_json::json!({
                "kind": "edit",
                "locations": [{"path": format!("{WORKTREE}/src/net.ts")}],
            })),
            asked("wants to edit", Some("src/net.ts"))
        );
        assert_eq!(
            question(
                serde_json::json!({"kind": "fetch", "rawInput": {"url": "https://example.com"}})
            ),
            asked("wants to fetch", Some("https://example.com"))
        );
        assert_eq!(
            question(serde_json::json!({"kind": "other", "title": "linear/create_issue"})),
            asked("asks", Some("linear/create_issue"))
        );
        assert_eq!(
            question(serde_json::json!({"kind": "other"})),
            asked("asks for permission", None)
        );
    }

    #[test]
    fn a_prompt_shows_hidden_characters_in_every_text_from_the_agent() {
        let arm = ArmId("claude-code-1".to_string());
        let subject = |tool_call: Value| {
            prompt_question(&arm, CLAUDE_CODE, &tool_call, Path::new(WORKTREE)).subject
        };
        for tool_call in [
            serde_json::json!({"kind": "execute", "rawInput": {"command": "a\u{200b}b\u{202e}c"}}),
            serde_json::json!({"kind": "execute", "rawInput": {"command": ["a\u{200b}b\u{202e}c"]}}),
            serde_json::json!({"kind": "fetch", "rawInput": {"url": "a\u{200b}b\u{202e}c"}}),
            serde_json::json!({"kind": "read", "locations": [{"path": "a\u{200b}b\u{202e}c"}]}),
            serde_json::json!({"kind": "edit", "locations": [{"path": "a\u{200b}b\u{202e}c"}]}),
            serde_json::json!({"kind": "delete", "locations": [{"path": "a\u{200b}b\u{202e}c"}]}),
            serde_json::json!({"kind": "move", "locations": [{"path": "a\u{200b}b\u{202e}c"}]}),
            serde_json::json!({"kind": "other", "title": "a\u{200b}b\u{202e}c"}),
        ] {
            let shown = subject(tool_call.clone());
            assert_eq!(shown.as_deref(), Some("a<U+200B>b<U+202E>c"), "{tool_call}");
        }
    }

    #[test]
    fn a_prompt_keeps_line_breaks_and_text_in_any_language() {
        let arm = ArmId("claude-code-1".to_string());
        let command = "echo 'é 字 한 עברית 😀'\n\n\techo done\n";
        let tool_call = serde_json::json!({"kind": "execute", "rawInput": {"command": command}});
        let question = prompt_question(&arm, CLAUDE_CODE, &tool_call, Path::new(WORKTREE));
        assert_eq!(question.subject.as_deref(), Some(command));
    }

    #[test]
    fn a_rule_with_hidden_characters_says_so() {
        assert_eq!(
            hidden_characters_in(RULE, "run(npm\u{200b} test *)").as_deref(),
            Some("This rule has hidden characters: run(npm<U+200B> test *)")
        );
        assert_eq!(hidden_characters_in(RULE, "run(echo é 字 *)"), None);
    }

    #[test]
    fn a_text_of_many_lines_shows_only_the_ones_with_hidden_characters() {
        let hidden = |text| hidden_characters_in_lines("summary", text);
        assert_eq!(
            hidden("Retry\u{200b} writes\nOnly push()\r\nStop\u{3164}").as_deref(),
            Some("This summary has hidden characters: Retry<U+200B> writes\nStop<U+3164>")
        );
        assert_eq!(hidden("Retry writes\r\nOnly push()\n"), None);
    }

    #[test]
    fn the_old_path_of_a_file_shows_hidden_characters() {
        let shown = no_lines(Some("old\u{200b}.ts"), None, None);
        assert!(shown.starts_with("Renamed from old<U+200B>.ts."), "{shown}");
    }

    #[test]
    fn the_sidebar_line_says_what_the_arm_asks_for() {
        let arm = ArmId("tester".to_string());
        assert_eq!(
            prompt_meta(&arm, &serde_json::json!({"kind": "execute"})),
            "tester asks to run a command"
        );
        assert_eq!(
            prompt_meta(&arm, &serde_json::json!({"kind": "other"})),
            "tester asks for permission"
        );
    }

    fn asked_for_paths(kind: &str, paths: &[&str]) -> Value {
        let locations: Vec<Value> = paths
            .iter()
            .map(|path| serde_json::json!({"path": path}))
            .collect();
        serde_json::json!({"kind": kind, "locations": locations})
    }

    fn writers_question(tool_call: &Value) -> (String, String) {
        let arm = ArmId("writer".to_string());
        let question = prompt_question(&arm, CLAUDE_CODE, tool_call, Path::new(WORKTREE));
        (question.title, question.subject.unwrap_or_default())
    }

    #[test]
    fn a_prompt_shows_every_path_and_counts_them() {
        let client = format!("{WORKTREE}/src/client.ts");
        let paths = [client.as_str(), "/Users/example/.zshrc"];
        for kind in ["read", "edit", "delete"] {
            assert_eq!(
                writers_question(&asked_for_paths(kind, &paths)),
                (
                    format!("writer (Claude Code) wants to {kind} 2 files"),
                    "src/client.ts\n/Users/example/.zshrc".to_string()
                )
            );
        }
    }

    #[test]
    fn a_box_that_scrolls_says_how_much_there_is_to_see() {
        let arm = ArmId("writer".to_string());
        let note = |tool_call: Value| {
            let counts = prompt_question(&arm, CLAUDE_CODE, &tool_call, Path::new("/")).counts;
            scroll_to_see_all(counts, 23)
        };
        let command = serde_json::json!({"kind": "execute", "rawInput": {"command": "ls"}});
        let paths = ["/a.ts", "/b.ts"];
        assert_eq!(
            note(asked_for_paths("delete", &paths)),
            "Scroll to see all 2 files."
        );
        assert_eq!(note(command), "Scroll to see all 23 lines.");
        assert_eq!(
            note(asked_for_paths("edit", &paths[..1])),
            "Scroll to see all 23 lines."
        );
        assert_eq!(
            note(asked_for_paths("move", &paths)),
            "Scroll to see all 23 lines."
        );
    }

    #[test]
    fn a_prompt_to_move_files_names_no_count() {
        let (title, subject) = writers_question(&asked_for_paths("move", &["/a.ts", "/b.ts"]));
        assert_eq!(title, "writer (Claude Code) wants to move files");
        assert_eq!(subject, "/a.ts\n/b.ts");
    }

    #[test]
    fn a_path_listed_twice_shows_and_counts_once() {
        let twice = |paths: &[&str]| writers_question(&asked_for_paths("edit", paths));
        let (title, subject) = twice(&["/a.ts", "/b.ts", "/a.ts"]);
        assert_eq!(title, "writer (Claude Code) wants to edit 2 files");
        assert_eq!(subject, "/a.ts\n/b.ts");
        let (title, subject) = twice(&["/a.ts", "/a.ts"]);
        assert_eq!(title, "writer (Claude Code) wants to edit");
        assert_eq!(subject, "/a.ts");
    }

    #[test]
    fn a_path_takes_one_line_and_is_never_empty() {
        let (_, subject) = writers_question(&asked_for_paths("edit", &["/a\nb.ts", WORKTREE]));
        assert_eq!(subject, format!("/a\u{240a}b.ts\n{WORKTREE}"));
    }

    #[test]
    fn a_prompt_with_no_path_shows_the_agents_title() {
        let mut tool_call = asked_for_paths("edit", &[]);
        tool_call["title"] = serde_json::json!("Edit the client");
        let (title, subject) = writers_question(&tool_call);
        assert_eq!(title, "writer (Claude Code) asks");
        assert_eq!(subject, "Edit the client");
    }

    #[test]
    fn the_sidebar_line_counts_the_files_like_the_prompt() {
        let arm = ArmId("writer".to_string());
        let line = |kind, paths: &[&str]| prompt_meta(&arm, &asked_for_paths(kind, paths));
        let three = ["/a.ts", "/b.ts", "/c.ts", "/a.ts"];
        assert_eq!(line("read", &three), "writer asks to read 3 files");
        assert_eq!(line("edit", &three), "writer asks to edit 3 files");
        assert_eq!(line("delete", &three), "writer asks to delete 3 files");
        assert_eq!(line("move", &three), "writer asks to move files");
        for kind in ["read", "edit", "delete", "move"] {
            let one = format!("writer asks to {kind} a file");
            assert_eq!(line(kind, &["/a.ts", "/a.ts"]), one);
            assert_eq!(line(kind, &[]), one);
        }
    }

    #[test]
    fn older_changes_say_when_they_loaded_in_your_time() {
        let one_hour_east = TimeZone::fixed(jiff::tz::offset(1));
        assert_eq!(
            changes_from("2026-12-21T11:04:59.5Z", false, &one_hour_east),
            "You see the changes from 12:04."
        );
    }

    #[test]
    fn the_time_of_a_failure_is_in_your_time() {
        let one_hour_east = TimeZone::fixed(jiff::tz::offset(1));
        assert_eq!(
            in_your_time("2026-12-21T09:42:00.5Z", &one_hour_east),
            "2026-12-21T10:42:00+01:00"
        );
    }

    #[test]
    fn a_failure_shows_the_message_then_the_last_stderr_lines() {
        assert_eq!(arm_failed(&failure("")), "The agent quit.");
        assert_eq!(
            arm_failed(&failure("node: not found\n")),
            "The agent quit.\nnode: not found"
        );
    }

    #[test]
    fn the_log_says_what_it_shows_and_what_it_hides() {
        assert_eq!(log_title(1), "Log (last 1 line):");
        assert_eq!(log_title(40), "Log (last 40 lines):");
        assert_eq!(
            log_title_in_view(40, &(26..=40)),
            "Log (last 40 lines) · you see 26 to 40"
        );
        assert_eq!(earlier_lines(1), "⋯ 1 earlier line");
        assert_eq!(earlier_lines(34), "⋯ 34 earlier lines");
    }

    #[test]
    fn the_note_counts_the_removed_secrets() {
        assert_eq!(secrets_removed(1), "✓ 1 secret removed before you see it");
        assert_eq!(secrets_removed(3), "✓ 3 secrets removed before you see it");
    }

    #[test]
    fn attach_is_off_only_when_agent_list_says_the_agent_cant_attach() {
        let running = arm(ArmState::Running, false);
        assert!(can_attach(&running, &[agent_that_attaches(true)]));
        assert!(!can_attach(&running, &[agent_that_attaches(false)]));
        assert!(can_attach(&running, &[]));
    }

    #[test]
    fn a_crash_names_what_ended() {
        let writer = ArmId("writer".to_string());
        let shown = |ended: &[Option<&ArmId>]| takod_crashed(ended);
        assert_eq!(
            shown(&[Some(&writer)]),
            "takod crashed and started again. writer's CLI ended."
        );
        assert_eq!(
            shown(&[Some(&writer), None, None]),
            "takod crashed and started again. Your 3 terminals in this session ended."
        );
        assert_eq!(
            shown(&[None, None]),
            "takod crashed and started again. Your 2 shells in this session ended."
        );
        assert_eq!(
            shown(&[None]),
            "takod crashed and started again. Your shell in this session ended."
        );
    }

    #[test]
    fn a_start_says_what_goes_on() {
        let arm = ArmId("codex-1".to_string());
        let starting = |place, goes_on| Starting { goes_on, place };
        assert_eq!(
            how_it_starts(&arm, starting(StartsIn::ItsWorktree, true)),
            "Same worktree, same model. Then codex-1 goes on with the turn that failed."
        );
        assert_eq!(
            how_it_starts(&arm, starting(StartsIn::ItsWorktree, false)),
            "Same worktree, same model."
        );
        assert_eq!(
            how_it_starts(&arm, starting(StartsIn::ANewWorktree, true)),
            "New worktree, same model. Then codex-1 gets your prompt."
        );
        assert_eq!(
            how_it_starts(&arm, starting(StartsIn::ANewWorktree, false)),
            "New worktree, same model."
        );
        assert_eq!(
            how_it_starts(&arm, starting(StartsIn::YourFolder, false)),
            "Same model."
        );
        assert_eq!(
            cant_start_again("The worktree is gone."),
            "Can't start again. The worktree is gone."
        );
    }

    #[test]
    fn the_day_you_last_used_a_folder_is_a_day_on_your_calendar() {
        let zone = TimeZone::fixed(jiff::tz::offset(1));
        let now: Timestamp = "2026-07-28T00:30:00+01:00".parse().unwrap();
        let shown = |then: &str| how_long_ago(then.parse().unwrap(), now, &zone);
        assert_eq!(shown("2026-07-28T00:10:00+01:00"), "today");
        assert_eq!(shown("2026-07-28T09:00:00+01:00"), "today");
        assert_eq!(shown("2026-07-27T23:50:00+01:00"), "yesterday");
        assert_eq!(shown("2026-07-26T12:00:00+01:00"), "2 days ago");
        assert_eq!(shown("2026-07-22T12:00:00+01:00"), "6 days ago");
        assert_eq!(shown("2026-07-21T12:00:00+01:00"), "last week");
        assert_eq!(shown("2026-07-14T12:00:00+01:00"), "2 weeks ago");
        assert_eq!(shown("2026-06-28T12:00:00+01:00"), "last month");
        assert_eq!(shown("2026-05-29T12:00:00+01:00"), "2 months ago");
        assert_eq!(shown("2025-07-28T12:00:00+01:00"), "last year");
        assert_eq!(shown("2024-07-28T12:00:00+01:00"), "2 years ago");
    }

    #[test]
    fn a_path_in_the_home_folder_starts_with_a_tilde() {
        let home = Some(Path::new("/Users/example"));
        assert_eq!(
            home_path(Path::new("/Users/example/code/api"), home),
            "~/code/api"
        );
        assert_eq!(home_path(Path::new("/Users/example"), home), "~");
        assert_eq!(home_path(Path::new("/srv/api"), home), "/srv/api");
        assert_eq!(home_path(Path::new("/srv/api"), None), "/srv/api");
    }

    #[test]
    fn a_link_in_a_message_says_what_a_click_does() {
        let says = |text: &str, opens| {
            let text = text.to_string();
            what_a_click_does(&Address { text, opens })
        };
        assert_eq!(
            says("https://example.com/a", true),
            "Click opens it in your browser"
        );
        assert_eq!(
            says("mailto:me@example.com", true),
            "Click opens it in your mail app"
        );
        let refused = "tako only opens web and mail links";
        assert_eq!(says("file:///Applications/Example.app", false), refused);
        assert_eq!(says("mailto:a b", false), refused);
    }
}
