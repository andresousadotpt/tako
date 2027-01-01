use crate::definitions::bot::Bot;
use crate::loops::handoff::Handoff;
use crate::loops::prompt::{self, Given};

const HOW_IT_WORKS: &str = "How you work:
- Nobody reads along, so a question in your text gets no answer.
- Don't guess. When you can't find something, or the user must decide, call tako's `ask` tool with one question. Your run stops, and goes on with the answer.
- tako runs you in a sandbox. You can only write in this folder.
- When tako refuses a command, try another way or leave it out. tako lists it in your report.
- Don't commit, push, or open a pull request. tako commits what you leave in this folder when your run ends. When your goal asks for a pull request, give `done` its title and text, and tako opens a draft.
- To read a pull request, its checks, or a failed check's log, call tako's `pull_request_read` and `check_log` tools. The sandbox has no login for your git host.
- When your goal is met, or nothing is left to do, call tako's `done` tool with a short report: what you found, what you changed, and what is left for the user. Then stop.";
const GO_ON_OR_END: &str = "Your run isn't over. Go on with your goal. If you are done, or nothing is left to do, call tako's `done` tool with your report. If you need the user, call `ask`.";

const AFTER_ITS_LOOP: &str = "Its changes are in your folder. Check them, and go on with your goal. If nothing is left to do, call tako's `done` tool with your report.";

pub fn first(bot: &Bot) -> String {
    let goal = &bot.goal;
    let mut text = format!(
        "You are {}, a bot that works for the user.\n\nYour goal:\n{goal}\n\nThe user started you.\n\n{HOW_IT_WORKS}",
        bot.name
    );
    if let Some(name) = &bot.loop_name {
        text.push_str(&format!("\n\n{}", how_its_loop_works(name)));
    }
    if !bot.knowledge.paths.is_empty() {
        let paths = bot.knowledge.paths.join("\n- ");
        text.push_str(&format!("\n\nRead these files for your goal:\n- {paths}"));
    }
    text
}

fn how_its_loop_works(name: &str) -> String {
    format!(
        "You have the {name} loop. Its arms do one task in the code of your folder, one after the other, and check each other's work. It costs more than your own work, so use it only when the task needs it. Call tako's `loop_run` tool with the whole task, because its arms don't know your goal. Then end your turn. tako sends you what they hand over."
    )
}

pub fn after_its_loop(how: &str, handoffs: &[(String, Handoff)]) -> String {
    let given: Vec<Given> = handoffs
        .iter()
        .map(|(from, handoff)| Given { from, handoff })
        .collect();
    let parts = [
        Some(how.to_string()),
        prompt::handed_over(&given),
        Some(AFTER_ITS_LOOP.to_string()),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n")
}

pub fn go_on_or_end() -> &'static str {
    GO_ON_OR_END
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::definitions::bot::BOTS;

    fn bot(fields: &str) -> Bot {
        let text = format!("---\nname: triage\n{fields}---\n\nSort the new issues.\n");
        (BOTS.parse)(Path::new("/bots/triage.md"), &text).unwrap()
    }

    #[test]
    fn the_first_message_has_the_goal_and_says_how_to_end() {
        let text = first(&bot(""));
        assert!(text.contains("Your goal:\nSort the new issues.\n"));
        assert!(text.contains("`done`") && text.contains("`ask`"));
        assert!(!text.contains("Read these files"));
    }

    #[test]
    fn only_a_bot_with_a_loop_hears_about_it() {
        assert!(!first(&bot("")).contains("loop_run"));
        let text = first(&bot("loop: feature\n"));
        assert!(text.contains("You have the feature loop."));
        assert!(text.contains("`loop_run`"));
    }

    #[test]
    fn a_bot_gets_what_its_loop_handed_over() {
        let handoff = Handoff {
            summary: "The retry works.".to_string(),
            decisions: String::new(),
            files: Vec::new(),
        };
        let text = after_its_loop(
            "The feature loop is done.",
            &[("Writer".to_string(), handoff)],
        );
        assert!(text.starts_with("The feature loop is done."));
        assert!(text.contains("<handoff from=\"Writer\">"));
        assert!(text.contains("The retry works."));
        assert!(text.ends_with("with your report."));
        assert!(!after_its_loop("It stopped.", &[]).contains("handoff"));
    }

    #[test]
    fn the_first_message_lists_the_knowledge_files() {
        let text = first(&bot("knowledge: [library, docs/labels.md]\n"));
        assert!(text.ends_with("Read these files for your goal:\n- docs/labels.md"));
    }
}
