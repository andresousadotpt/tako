use crate::definitions::bot::Bot;

const HOW_IT_WORKS: &str = "How you work:
- Nobody reads along, so a question in your text gets no answer.
- Don't guess. When you can't find something, or the user must decide, call tako's `ask` tool with one question. Your run stops, and goes on with the answer.
- tako runs you in a sandbox. You can only write in this folder.
- When tako refuses a command, try another way or leave it out. tako lists it in your report.
- Don't commit, push, or open a pull request. tako commits what you leave in this folder when your run ends. When your goal asks for a pull request, give `done` its title and text, and tako opens a draft.
- To read a pull request, its checks, or a failed check's log, call tako's `pull_request_read` and `check_log` tools. The sandbox has no login for your git host.
- When your goal is met, or nothing is left to do, call tako's `done` tool with a short report: what you found, what you changed, and what is left for the user. Then stop.";
const GO_ON_OR_END: &str = "Your run isn't over. Go on with your goal. If you are done, or nothing is left to do, call tako's `done` tool with your report. If you need the user, call `ask`.";

pub fn first(bot: &Bot) -> String {
    let goal = &bot.goal;
    let mut text = format!(
        "You are {}, a bot that works for the user.\n\nYour goal:\n{goal}\n\nThe user started you.\n\n{HOW_IT_WORKS}",
        bot.name
    );
    if !bot.knowledge.paths.is_empty() {
        let paths = bot.knowledge.paths.join("\n- ");
        text.push_str(&format!("\n\nRead these files for your goal:\n- {paths}"));
    }
    text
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
    fn the_first_message_lists_the_knowledge_files() {
        let text = first(&bot("knowledge: [library, docs/labels.md]\n"));
        assert!(text.ends_with("Read these files for your goal:\n- docs/labels.md"));
    }
}
