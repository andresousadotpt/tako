use tako_protocol::blank::Blank;
use tako_protocol::learner::Ability;
use tako_protocol::learning_session::{Form, Topic};

use super::learning_run::LearningRun;
use crate::loops::prompt::HAND_OVER_AGAIN;

const THE_SESSION: &str = "# The learning session\n\nThe user learns one idea, and does part of it. Nothing here ships. Plan for";
const FIND_THE_IDEA: &str = "\
Find one idea in this topic that fits in that time, and the sources that show it: lines of code, or pages. Open each source. Hand over the idea and where its sources are, not a summary of the repo.

If no source shows it, call tako's `result_set` tool with `passed` set to false, and say in `why` where you looked. Otherwise, don't call it.";
const YOUR_JOB: &str = "# How the user learns it\n\n";
const EXAMPLE_FIRST: &str = "\
This is new to the user. First write one worked example of the idea, in code that runs. Explain each step of it in one short sentence in your message: what it does, and why.

Then leave a similar part for the user to write: the same idea in another place.";
const TRY_FIRST: &str = "\
The user knows a part of this, so they try first. Leave them a part that needs the idea. Give no example and no hint.

Hand your own version of that part to tako, in `own`. Start it with the line that names it. The user sees it next to theirs, after they wrote it. Never put it in a file, and never say in a message or in your handoff how you would do it.";
const WRITE_IT_ALL: &str = "\
The user knows this, so they write it all. Leave them the whole part that needs the idea. Say what it must do, and nothing on how.";
const THE_PART: &str = "# The part for the user\n\nLeave ";
const HOW_TO_LEAVE_IT: &str = "\
It must have a real decision in it, like what to do when a call fails, and fit in the time.

Write everything else first. In place of the user's part, put a stub that builds. Then call tako's `blank_leave` tool once. Name the part in your handoff.";
const IN_A_COPY: &str = "You work in a copy of the repo. So you can use its real code, and take a part out of it for the user.";
const IN_NEW_FILES: &str =
    "Make new files only. Never change, move, or delete a file that is there.";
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
pub const ASK_THE_IDEA: &str = "\
The user did their part. Now they explain the idea back, in one or two sentences. Ask for it.

- Ask why it works, or what breaks without it, like: Why does the client make the key, and not the server?
- Ask about the one idea of this session, not about their code.
- Never give the answer away, not in the question and not in your message.

Call tako's `question_ask` tool once. Then end your turn.";
const CHECK_THE_IDEA: &str = "\
The user explains the idea of this session back. Check it against the sources of the session.

- Call tako's `answer_check` tool once. Then end your turn. The user waits.
- `right` is true when they name the real reason. Judge the idea, not the words.
- `why` is one short sentence. When it's right, say what makes it true. When it isn't, name the one biggest gap, not the whole answer.
- `at` is the line that proves it, if there is one in the repo.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForAnArm {
    FindsTheIdea,
    LeavesAPart {
        form: Form,
        size: &'static str,
        code_goes: CodeGoes,
    },
    Helps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeGoes {
    InACopy,
    InNewFiles,
}

pub fn for_an_arm(own: &LearningRun, job: ForAnArm) -> String {
    let topic = in_words(&own.topic);
    let mut parts = vec![format!("{THE_SESSION} {} minutes.\n\n{topic}", own.minutes)];
    match job {
        ForAnArm::FindsTheIdea => parts.push(FIND_THE_IDEA.to_string()),
        ForAnArm::LeavesAPart {
            form,
            size,
            code_goes,
        } => {
            parts.push(format!("{YOUR_JOB}{}", how_to_teach(form)));
            parts.push(format!("{THE_PART}{size}.\n\n{HOW_TO_LEAVE_IT}"));
            parts.push(where_it_goes(code_goes).to_string());
        }
        ForAnArm::Helps => {}
    }
    parts.join("\n\n")
}

fn how_to_teach(form: Form) -> &'static str {
    match form {
        Form::ExampleFirst => EXAMPLE_FIRST,
        Form::TryFirst => TRY_FIRST,
        Form::WriteItAll => WRITE_IT_ALL,
    }
}

fn where_it_goes(code_goes: CodeGoes) -> &'static str {
    match code_goes {
        CodeGoes::InACopy => IN_A_COPY,
        CodeGoes::InNewFiles => IN_NEW_FILES,
    }
}

pub fn leave_another(blank: &Blank, why: &str) -> String {
    let Blank { name, path, .. } = blank;
    format!(
        "The user gets another part to write, because `{name}` in `{path}` needs no decision: {why}\n\nWrite that one yourself. Then leave another part of the same size, where two good developers would write code that behaves in different ways. Call tako's `blank_leave` tool once more.\n\n{HAND_OVER_AGAIN}"
    )
}

pub fn ask_the_idea(topic: &Topic) -> String {
    format!("{ASK_THE_IDEA}\n\n# The topic\n\n{}", in_words(topic))
}

pub fn check_the_idea(question: &str, sentence: &str) -> String {
    format!(
        "{CHECK_THE_IDEA}\n\n# The question\n\n{question}\n\n# What the user says\n\n{sentence}"
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    fn told(form: Form, code_goes: CodeGoes) -> String {
        let own = LearningRun::about("How a retry keeps its key", None);
        let size = "one function or one test";
        let job = ForAnArm::LeavesAPart {
            form,
            size,
            code_goes,
        };
        for_an_arm(&own, job)
    }

    #[test]
    fn each_form_says_what_the_writer_gives_away() {
        let example = told(Form::ExampleFirst, CodeGoes::InACopy);
        let tries = told(Form::TryFirst, CodeGoes::InACopy);
        let writes = told(Form::WriteItAll, CodeGoes::InACopy);

        assert!(example.contains("one worked example"), "{example}");
        assert!(tries.contains("in `own`"), "{tries}");
        assert!(writes.contains("nothing on how"), "{writes}");
        for other in [&example, &writes] {
            assert!(!other.contains("`own`"), "{other}");
        }
        for form in [example, tries, writes] {
            assert!(form.contains("25 minutes"), "{form}");
            assert!(form.contains("Leave one function or one test."), "{form}");
            assert!(form.contains(IN_A_COPY), "{form}");
        }
    }

    #[test]
    fn in_your_own_folder_the_writer_makes_new_files_only() {
        let told = told(Form::ExampleFirst, CodeGoes::InNewFiles);
        assert!(told.contains(IN_NEW_FILES), "{told}");
        assert!(!told.contains(IN_A_COPY), "{told}");
    }

    #[test]
    fn an_arm_that_leaves_no_part_gets_only_the_topic() {
        let own = LearningRun::about("How a retry keeps its key", None);
        let told = for_an_arm(&own, ForAnArm::Helps);
        assert!(told.contains("How a retry keeps its key"), "{told}");
        assert!(!told.contains("blank_leave"), "{told}");
    }
}
