use tako_protocol::learner::Ability;
use tako_protocol::learning_session::Topic;

use super::learning_run::LearningRun;

const THE_SESSION: &str = "# The learning session\n\nThe user learns one idea, and does part of it. Nothing here ships. Plan for";
const FIND_THE_IDEA: &str = "\
Find one idea in this topic that fits in that time, and the sources that show it: lines of code, or pages. Open each source. Hand over the idea and where its sources are, not a summary of the repo.

If no source shows it, call tako's `result_set` tool with `passed` set to false, and say in `why` where you looked. Otherwise, don't call it.";
const ASK_FIRST: &str = "\
The user is about to learn one idea, and guesses first. Write 2 or 3 questions about it, from what you were given.

- Ask how it works, or why, like: A retry sends the same write again. What happens?
- Give 3 short answers that a good developer could believe. Exactly one is right.
- `answer` is one short sentence that says what is right. The user reads it after the last question.
- Each question has a source that shows its answer: `path` and `line` for code, or `url` for a page that an arm opened.
- `concepts` has 1 to 3 names for the idea, in the words a developer would search for.
- `look_for` says what to watch for in the next step, like: who makes the key, and when.
- Never give an answer away, not in another question and not in your message.

Call tako's `pretest_ask` tool once. Then end your turn. The user waits.";

pub fn for_an_arm(own: &LearningRun, finds_the_idea: bool) -> String {
    let topic = in_words(&own.topic);
    let mut parts = vec![format!("{THE_SESSION} {} minutes.\n\n{topic}", own.minutes)];
    parts.extend(finds_the_idea.then(|| FIND_THE_IDEA.to_string()));
    parts.join("\n\n")
}

pub fn ask_first(topic: &Topic, weakest: Option<Ability>) -> String {
    let mut parts = vec![
        ASK_FIRST.to_string(),
        format!("# The topic\n\n{}", in_words(topic)),
    ];
    parts.extend(weakest.map(|ability| {
        let name = name_of(ability);
        format!(
            "At least one question has `ability` set to `{name}`. The user gets that wrong most often."
        )
    }));
    parts.join("\n\n")
}

pub fn name_of(ability: Ability) -> &'static str {
    match ability {
        Ability::Understanding => "understanding",
        Ability::Reading => "reading",
        Ability::Debugging => "debugging",
    }
}

fn in_words(topic: &Topic) -> String {
    let mut lines = vec![format!("Topic: {}", topic.name)];
    if !topic.files.is_empty() {
        let files: Vec<String> = topic.files.iter().map(|file| format!("`{file}`")).collect();
        lines.push(format!("Files: {}", files.join(", ")));
    }
    if !topic.concepts.is_empty() {
        lines.push(format!("Concepts: {}", topic.concepts.join(", ")));
    }
    lines.join("\n")
}
