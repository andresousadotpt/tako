use serde_json::Value;
use tako_protocol::activity::{EndedTurn, HowItEnded, LinesChanged};
use tako_protocol::arm::ArmId;
use tako_terminal::visible;

use super::{added_lines, prompt_meta, removed_lines, text_at, thousands};

pub const ACTIVITY: &str = "Activity";
pub const WORKING: &str = "working";
pub const NO_ARM_RAN_THE_TESTS: &str = "No arm ran the tests.";

pub fn actions(count: u32) -> String {
    match count {
        1 => "1 action".to_string(),
        count => format!("{} actions", thousands(count)),
    }
}

pub fn actions_link(count: u32) -> String {
    format!("{}  ›", actions(count))
}

pub fn asks(arm: &ArmId, tool_call: &Value) -> String {
    let is_a_command = text_at(tool_call, "/kind") == Some("execute");
    let command = text_at(tool_call, "/rawInput/command").or_else(|| text_at(tool_call, "/title"));
    match command.filter(|_| is_a_command) {
        Some(command) => format!("asks to run: {}", one_line(command)),
        None => {
            let asks = prompt_meta(arm, tool_call);
            let name = format!("{arm} ");
            asks.strip_prefix(&name).unwrap_or(&asks).to_string()
        }
    }
}

pub fn paused(agent: &str, until: Option<&str>) -> String {
    match until {
        Some(until) => format!("paused: {agent} limit, until {until}"),
        None => format!("paused: {agent} limit"),
    }
}

pub fn waits_for(whom: &str) -> String {
    format!("waits for {whom}")
}

pub fn does(title: &str) -> String {
    one_line(title)
}

pub fn ended_with_no_details(how: HowItEnded) -> &'static str {
    match how {
        HowItEnded::Done => "done",
        HowItEnded::Failed => "failed",
        HowItEnded::Stopped => "stopped by you",
    }
}

pub fn ended(turn: &EndedTurn, repos: usize) -> String {
    let says = turn.says.as_deref().map(one_line);
    let changed = turn.changed.as_ref().map(lines_in);
    match (turn.how, changed, says) {
        (HowItEnded::Failed, _, Some(why)) => format!("failed: {why}"),
        (HowItEnded::Failed, _, None) => "failed".to_string(),
        (HowItEnded::Stopped, Some(changed), _) => format!("stopped by you, {changed}"),
        (HowItEnded::Stopped, None, _) => "stopped by you".to_string(),
        (HowItEnded::Done, Some(changed), _) => format!("done, {changed}"),
        (HowItEnded::Done, None, Some(says)) => format!("done: {says}"),
        (HowItEnded::Done, None, None) => match turn.files_read {
            0 => "done".to_string(),
            files => read(files, repos),
        },
    }
}

fn read(files: u32, repos: usize) -> String {
    let files = match files {
        1 => "1 file".to_string(),
        files => format!("{} files", thousands(files)),
    };
    match repos {
        0 | 1 => format!("read {files}"),
        repos => format!("read {files} in {repos} repos"),
    }
}

fn lines_in(changed: &LinesChanged) -> String {
    let place = match &changed.only_file {
        Some(path) => visible(path.rsplit('/').next().unwrap_or(path)),
        None => format!("{} files", thousands(changed.files)),
    };
    let (added, removed) = (added_lines(changed.added), removed_lines(changed.removed));
    format!("{added} {removed} in {place}")
}

fn one_line(text: &str) -> String {
    visible(text.lines().next().unwrap_or_default().trim())
}

pub fn all_steps_done(steps: usize) -> String {
    match steps {
        1 => "The step is done.".to_string(),
        steps => format!("All {steps} steps done."),
    }
}

pub fn says(name: &str, says: &str) -> String {
    format!("{}: {}", visible(name), one_line(says))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn turn(how: HowItEnded) -> EndedTurn {
        EndedTurn {
            how,
            files_read: 0,
            changed: None,
            says: None,
        }
    }

    fn changed(files: u32, only_file: Option<&str>) -> Option<LinesChanged> {
        Some(LinesChanged {
            files,
            only_file: only_file.map(str::to_string),
            added: 9,
            removed: 2,
        })
    }

    #[test]
    fn a_turn_that_ended_says_what_it_did() {
        let done = || turn(HowItEnded::Done);
        let says = || Some("All 14 tests pass.".to_string());
        let one_file = changed(1, Some("src/sync/client.ts"));
        for (turn, repos, text) in [
            (done(), 1, "done"),
            (
                EndedTurn {
                    changed: one_file.clone(),
                    says: says(),
                    ..done()
                },
                1,
                "done, +9 −2 in client.ts",
            ),
            (
                EndedTurn {
                    changed: changed(2, None),
                    ..done()
                },
                1,
                "done, +9 −2 in 2 files",
            ),
            (
                EndedTurn {
                    says: says(),
                    ..done()
                },
                1,
                "done: All 14 tests pass.",
            ),
            (
                EndedTurn {
                    files_read: 19,
                    ..done()
                },
                2,
                "read 19 files in 2 repos",
            ),
            (
                EndedTurn {
                    changed: one_file,
                    ..turn(HowItEnded::Stopped)
                },
                1,
                "stopped by you, +9 −2 in client.ts",
            ),
            (turn(HowItEnded::Stopped), 1, "stopped by you"),
            (
                EndedTurn {
                    says: Some("The agent quit.".to_string()),
                    ..turn(HowItEnded::Failed)
                },
                1,
                "failed: The agent quit.",
            ),
        ] {
            assert_eq!(ended(&turn, repos), text);
        }
    }

    #[test]
    fn a_command_it_asks_for_shows_on_one_line() {
        let tester = ArmId("tester-1".to_string());
        let run = json!({"kind": "execute", "title": "Run tests", "rawInput": {"command": "pnpm test sync\n--watch"}});
        assert_eq!(asks(&tester, &run), "asks to run: pnpm test sync");
        let edit = json!({"kind": "edit", "title": "Edit client.ts"});
        assert_eq!(asks(&tester, &edit), "asks to edit a file");
    }

    #[test]
    fn hidden_characters_show() {
        let mut failed = turn(HowItEnded::Failed);
        failed.says = Some("No\u{200b} disk".to_string());
        assert!(!ended(&failed, 1).contains('\u{200b}'));
        assert!(!does("Edit\u{202e} a.ts").contains('\u{202e}'));
    }
}
