use tako_protocol::bot::{Bot, BotRunState};
use tako_protocol::task::{LoopRun, LoopRunState, LoopStopped};
use tako_protocol::types::WaitsFor;

use super::{blank, task};

pub const NEEDS_YOU: &str = "Needs you";
pub const WORKING: &str = "Working";
pub const WHILE_YOU_WAIT: &str = "While you wait";
pub const NOTHING_RUNS: &str = "Nothing runs";
pub const NOT_CONNECTED: &str = "tako isn't connected";
pub const OPEN_TAKO: &str = "Open tako";
pub const STOP_ALL_AND_QUIT: &str = "Stop all and quit";
pub const BOT: &str = "Bot";
pub const SCHEDULE: &str = "Schedule";
const ARM_FAILED: &str = "Arm failed";

pub fn more(lines: usize) -> String {
    format!("{lines} more…")
}

pub fn what_waits(waits_for: WaitsFor, run: Option<&LoopRun>) -> &'static str {
    match waits_for {
        WaitsFor::Permission => "Permission",
        WaitsFor::Guess => "Your guess waits",
        WaitsFor::Plan => "Plan ready",
        WaitsFor::Compare => task::COMPARE_READY,
        WaitsFor::Failed => ARM_FAILED,
        WaitsFor::Loop => match run.map(|run| &run.state) {
            Some(LoopRunState::Stopped {
                why: LoopStopped::ArmFailed { .. },
            }) => ARM_FAILED,
            Some(LoopRunState::Stopped { .. }) => "Stopped",
            Some(LoopRunState::WaitsForYourPart) => blank::IN_THE_SIDEBAR,
            _ => "Your turn",
        },
    }
}

pub fn what_a_bot_needs(bot: &Bot) -> Option<&'static str> {
    let newest = bot.newest.as_ref().map(|run| run.state);
    match newest {
        Some(BotRunState::Stuck) => Some("is stuck"),
        Some(BotRunState::Working) => None,
        _ if !bot.on => None,
        _ if bot.paused.is_some() => Some("is paused"),
        Some(BotRunState::Failed) => Some("failed"),
        _ => None,
    }
}

pub fn has_failed(schedule: &str) -> String {
    format!("{schedule} failed")
}
