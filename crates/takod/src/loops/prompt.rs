use super::handoff::Handoff;

macro_rules! how_you_write {
    () => {
        "\
# How you write

Keep it short and plain. Use short sentences, common words, and the active voice. Explain a term the first time you use it. Show code or a diff instead of describing it. Ask one question at a time."
    };
}

pub const RULES: &str = concat!(
    "\
You are one arm of a loop in tako. Each arm does one part of the task, and the next arm gets your handoff, not your transcript.

",
    how_you_write!(),
    "

# Your handoff

End your last message with these three headings. Keep them under 8,000 characters in total.

## Summary

What you found or did.

## Decisions

Every choice that the next arm must keep, one per line. Leave it empty if you made none.

## Files

The path of each large output, like a plan or a test log, one per line. Save it in `.tako/handoffs/`. If that folder isn't there, don't create it: write the output above your handoff."
);
pub const RULES_BESIDE_THE_LOOP: &str = concat!(
    "\
You are one arm of a loop in tako. You work next to the loop, not in one of its stages, and you hand nothing over.

",
    how_you_write!()
);
const RULES_ABOVE: &str = "You are one arm of a loop in tako. Your system prompt says how you write and how you hand over.";
const RULES_ABOVE_BESIDE_THE_LOOP: &str =
    "You are one arm of a loop in tako. Your system prompt says how you write.";
const TASK: &str = "\n\n# The task\n\n";
const ROLE: &str = "\n\n# Your role\n\n";
const STEP: &str = "# Your step\n\nDo only this step of the plan:\n\n";
const THIS_STAGE: &str = "# Your part in this loop\n\n";
const HANDOFFS: &str = "# What the arms before you handed over\n\nThis is what they wrote. Check what matters before you rely on it.";
const WORDS_AT_THE_GATE: &str = "# What the user wrote for you\n\nThe loop waited for the user before your turn. They wrote this:\n\n";
const CHANGES: &str = "# The changes so far\n\nThe diff of this task is in ";
const STEPS_CHANGED: &str = "# What each arm before you changed\n\nEach one did its step in a worktree of its own, so none of this is in yours. Take over only what you need, like the test that shows the bug.\n\n";
const ADD_STEPS: &str = "# Write the plan\n\nCall tako's `step_add` tool once for each step, in order. The user sees each step at once. Only the steps you add are the plan.";
const TELL_THE_STORY: &str = "\
# Say how to read your change

Before you end each turn, write `.tako/handoffs/story.yaml`. It tells the user which files to read first. Cover every change in this repo, not only your last step.

```yaml
why: Why the change was needed, in one or two short sentences.
main: [src/sync/client.ts]
side_effects:
    - what: 4 new tests, 1 changed mock
      paths: [src/sync/client.test.ts, src/sync/mock.ts]
```

`main` has the files that make the change, the most important one first. `side_effects` has the files that only follow from it. If every file here only follows from a change in another repo, leave out `main`. Don't name this file in your handoff.";
const LEAVE_A_PART: &str = "# Leave one part for the user\n\nThe user wants to learn by writing. Leave them one part of the code to write: ";
const HOW_TO_LEAVE_IT: &str = "\
Pick code with a real decision in it, like what to do when a call fails. If nothing in your work needs one, write it all yourself.

Write everything else first. In place of the user's part, put a stub that builds. Then call tako's `blank_leave` tool once. Don't write or say anywhere how you would do it. Name the part in your handoff, so the next arm knows that the user writes it.";
const SET_RESULT: &str = "# Say if the work passed\n\nBefore you end, call tako's `result_set` tool once. Set `passed` to false only when something must be fixed first, and say in `why` what is wrong and where.";
const FOR_A_BOT: &str = "\
# A bot started this loop

The user isn't there and answers nothing, so don't ask. When you can't decide something, say so in your handoff. tako runs you in a sandbox, where you can only write in this folder. Don't commit, push, or open a pull request.";
pub const HAND_OVER_AGAIN: &str = "End with your handoff again, under the same three headings.";
const WORK_CHANGED: &str = "The work changed since your last turn. Do your part of the task again.";
const DIDNT_END: &str = "Your last turn stopped before it ended. Look at what is already done, and go on with your part of the task.";
const SENT_BACK: &str = "Your work didn't pass. Fix what the review below says, and nothing else.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Given<'a> {
    pub from: &'a str,
    pub handoff: &'a Handoff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepChanged<'a> {
    pub step: &'a str,
    pub file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArmPrompt<'a> {
    pub task: &'a str,
    pub role: &'a str,
    pub this_stage: Option<&'a str>,
    pub learning_session: Option<String>,
    pub step: Option<&'a str>,
    pub handoffs: Vec<Given<'a>>,
    pub words_at_the_gate: Option<&'a str>,
    pub changes_files: Vec<String>,
    pub steps_changed: Vec<StepChanged<'a>>,
    pub writes_the_plan: bool,
    pub leaves_a_part: Option<&'a str>,
    pub tells_the_story: bool,
    pub says_if_it_passed: bool,
    pub works_beside_the_loop: bool,
    pub works_for_a_bot: bool,
}

impl ArmPrompt<'_> {
    pub fn text(&self) -> String {
        let mut parts = vec![self.role.trim().to_string()];
        parts.extend(self.this_stage.map(|part| format!("{THIS_STAGE}{part}")));
        parts.extend(self.learning_session.clone());
        parts.extend(self.step.map(|step| format!("{STEP}{step}")));
        parts.extend(handed_over(&self.handoffs));
        parts.extend(self.what_the_user_wrote());
        parts.extend(self.changes());
        parts.extend(self.changes_of_each_step());
        parts.extend(self.writes_the_plan.then(|| ADD_STEPS.to_string()));
        parts.extend(self.leaves_a_part.map(leave_a_part));
        parts.extend(self.tells_the_story.then(|| TELL_THE_STORY.to_string()));
        parts.extend(self.says_if_it_passed.then(|| SET_RESULT.to_string()));
        parts.extend(self.works_for_a_bot.then(|| FOR_A_BOT.to_string()));
        let rules = self.rules();
        format!("{rules}{TASK}{}{ROLE}{}", self.task, parts.join("\n\n"))
    }

    pub fn rules(&self) -> &'static str {
        if self.works_beside_the_loop {
            RULES_BESIDE_THE_LOOP
        } else {
            RULES
        }
    }

    fn changes(&self) -> Option<String> {
        let files: Vec<String> = self
            .changes_files
            .iter()
            .map(|file| format!("`{file}`"))
            .collect();
        (!files.is_empty()).then(|| format!("{CHANGES}{}.", files.join(" and ")))
    }

    fn changes_of_each_step(&self) -> Option<String> {
        let line = |own: &StepChanged<'_>| format!("- `{}`: {}", own.file, own.step);
        let lines: Vec<String> = self.steps_changed.iter().map(line).collect();
        (!lines.is_empty()).then(|| format!("{STEPS_CHANGED}{}", lines.join("\n")))
    }

    fn what_the_user_wrote(&self) -> Option<String> {
        self.words_at_the_gate
            .map(|words| format!("{WORDS_AT_THE_GATE}{words}"))
    }
}

pub fn handed_over(handoffs: &[Given<'_>]) -> Option<String> {
    let given: Vec<String> = handoffs
        .iter()
        .filter(|given| !given.handoff.is_empty())
        .map(|given| {
            let Given { from, handoff } = given;
            format!("<handoff from=\"{from}\">\n{}\n</handoff>", handoff.text())
        })
        .collect();
    (!given.is_empty()).then(|| format!("{HANDOFFS}\n\n{}", given.join("\n\n")))
}

fn leave_a_part(size: &str) -> String {
    format!("{LEAVE_A_PART}{size}.\n\n{HOW_TO_LEAVE_IT}")
}

pub fn next_step(step: &str) -> String {
    format!("{STEP}{step}\n\n{HAND_OVER_AGAIN}")
}

pub fn runs_again(again: &ArmPrompt<'_>) -> String {
    let parts = [
        Some(WORK_CHANGED.to_string()),
        handed_over(&again.handoffs),
        again.what_the_user_wrote(),
        again.changes(),
        again.changes_of_each_step(),
        again.says_if_it_passed.then(|| SET_RESULT.to_string()),
        Some(HAND_OVER_AGAIN.to_string()),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n")
}

pub fn goes_on(step: Option<&str>) -> String {
    let step = step
        .map(|step| format!("{STEP}{step}\n\n"))
        .unwrap_or_default();
    format!("{DIDNT_END}\n\n{step}{HAND_OVER_AGAIN}")
}

pub fn for_a_new_agent_session(first: &str, now: &str) -> String {
    format!("{first}\n\n# Now\n\n{now}")
}

pub fn sent_back(why: &str) -> String {
    format!("{SENT_BACK}\n\n<review>\n{why}\n</review>\n\n{HAND_OVER_AGAIN}")
}

pub fn without_the_rules(prompt: &str, rules: &str) -> String {
    let above = if rules == RULES_BESIDE_THE_LOOP {
        RULES_ABOVE_BESIDE_THE_LOOP
    } else {
        RULES_ABOVE
    };
    match prompt.strip_prefix(rules) {
        Some(rest) => format!("{above}{rest}"),
        None => prompt.to_string(),
    }
}

pub fn your_words(prompt: &str) -> &str {
    let starts = [
        RULES,
        RULES_ABOVE,
        RULES_BESIDE_THE_LOOP,
        RULES_ABOVE_BESIDE_THE_LOOP,
    ];
    let task = starts
        .iter()
        .find_map(|start| prompt.strip_prefix(start))
        .and_then(|rest| rest.strip_prefix(TASK));
    match task.and_then(|rest| rest.split_once(ROLE)) {
        Some((task, _)) => task,
        None => prompt,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::story::file::StoryFile;

    const TASK_TEXT: &str = "Add retry to the sync client.\n\nDon't send a write twice.";

    fn reader() -> Handoff {
        Handoff {
            summary: "The retry goes in `client.rs`.".to_string(),
            decisions: "- Retry only on 429.".to_string(),
            files: Vec::new(),
        }
    }

    fn for_the_writer(handoffs: Vec<Given<'_>>) -> ArmPrompt<'_> {
        ArmPrompt {
            task: TASK_TEXT,
            role: "You are the Writer.\n",
            handoffs,
            ..ArmPrompt::default()
        }
    }

    fn above_the_role(prompt: &ArmPrompt<'_>) -> String {
        prompt.text().split_once(ROLE).unwrap().0.to_string()
    }

    #[test]
    fn two_arms_of_one_task_share_everything_above_their_role() {
        let handoff = reader();
        let given = Given {
            from: "Reader",
            handoff: &handoff,
        };
        let tester = ArmPrompt {
            role: "You are the Tester.",
            says_if_it_passed: true,
            ..for_the_writer(vec![given])
        };

        assert_eq!(
            above_the_role(&tester),
            above_the_role(&for_the_writer(Vec::new()))
        );
    }

    #[test]
    fn only_an_arm_of_a_bot_hears_that_nobody_is_there() {
        let yours = for_the_writer(Vec::new());
        let of_a_bot = ArmPrompt {
            works_for_a_bot: true,
            ..yours.clone()
        };
        assert!(!yours.text().contains(FOR_A_BOT));
        assert!(of_a_bot.text().ends_with(FOR_A_BOT));
    }

    #[test]
    fn your_words_come_back_out_of_the_prompt() {
        let step = ArmPrompt {
            step: Some("Wrap push() in withRetry()"),
            ..for_the_writer(Vec::new())
        };

        assert_eq!(your_words(&step.text()), TASK_TEXT);
    }

    #[test]
    fn rules_in_the_system_prompt_leave_the_first_prompt() {
        let first = for_the_writer(Vec::new()).text();

        let sent = without_the_rules(&first, RULES);

        assert!(!sent.contains("# How you write"));
        assert!(sent.ends_with("You are the Writer."));
        assert_eq!(your_words(&sent), TASK_TEXT);
        assert_eq!(without_the_rules(TASK_TEXT, RULES), TASK_TEXT);
        assert_eq!(without_the_rules(&first, "Other rules."), first);
    }

    #[test]
    fn only_an_arm_beside_the_loop_gets_no_handoff_headings() {
        let headings = ["# Your handoff", "## Summary", "## Decisions", "## Files"];
        let in_a_stage = for_the_writer(Vec::new()).text();
        let beside = ArmPrompt {
            works_beside_the_loop: true,
            ..for_the_writer(Vec::new())
        };

        for heading in headings {
            assert!(in_a_stage.contains(heading), "{heading}");
            assert!(!beside.text().contains(heading), "{heading}");
        }
        assert!(beside.text().contains("# How you write"));
        assert_eq!(your_words(&beside.text()), TASK_TEXT);

        let sent = without_the_rules(&beside.text(), beside.rules());

        assert!(!sent.contains("# How you write"));
        assert!(!sent.contains("hand over"));
        assert_eq!(your_words(&sent), TASK_TEXT);
    }

    #[test]
    fn a_new_agent_session_gets_the_task_and_what_to_do_now() {
        let first = for_the_writer(Vec::new()).text();

        let again = for_a_new_agent_session(&first, &sent_back("The retry has no limit."));

        assert_eq!(your_words(&again), TASK_TEXT);
        assert!(again.contains("You are the Writer."));
        assert!(again.contains("The retry has no limit."));
    }

    #[test]
    fn an_arm_that_goes_on_gets_its_step_again() {
        assert!(goes_on(Some("Wrap push() in withRetry()")).contains("Wrap push()"));
        assert!(!goes_on(None).contains("Your step"));
    }

    #[test]
    fn a_prompt_you_typed_is_all_yours() {
        for typed in [TASK_TEXT, "", "# The task\n\nFix it\n\n# Your role\n\nNone"] {
            assert_eq!(your_words(typed), typed);
        }
    }

    #[test]
    fn an_arm_gets_only_the_parts_it_needs() {
        let plain = for_the_writer(Vec::new()).text();
        for part in [
            THIS_STAGE,
            STEP,
            HANDOFFS,
            CHANGES,
            ADD_STEPS,
            TELL_THE_STORY,
            SET_RESULT,
        ] {
            assert!(!plain.contains(part), "{part}");
        }

        let every_part = ArmPrompt {
            this_stage: Some("Fix only what the evidence proves."),
            step: Some("Wrap push() in withRetry()"),
            changes_files: vec![".tako/handoffs/changes.diff".to_string()],
            writes_the_plan: true,
            tells_the_story: true,
            says_if_it_passed: true,
            ..for_the_writer(Vec::new())
        }
        .text();
        for part in [
            THIS_STAGE,
            STEP,
            CHANGES,
            ADD_STEPS,
            TELL_THE_STORY,
            SET_RESULT,
        ] {
            assert!(every_part.contains(part), "{part}");
        }
    }

    #[test]
    fn each_handoff_names_its_arm_and_an_empty_one_is_left_out() {
        let (full, empty) = (reader(), Handoff::default());
        let given = |from, handoff| Given { from, handoff };

        let text = for_the_writer(vec![given("Reader", &full), given("Skeptic", &empty)]).text();

        assert!(text.contains("<handoff from=\"Reader\">\n## Summary\n\nThe retry goes"));
        assert!(!text.contains("Skeptic"));
    }

    #[test]
    fn an_arm_learns_what_each_step_changed_and_where_the_diff_is() {
        let changed = || {
            vec![StepChanged {
                step: "The cache is stale",
                file: ".tako/handoffs/tester-2.diff".to_string(),
            }]
        };
        let line = "- `.tako/handoffs/tester-2.diff`: The cache is stale";

        let first = ArmPrompt {
            steps_changed: changed(),
            ..for_the_writer(Vec::new())
        };
        let again = runs_again(&ArmPrompt {
            steps_changed: changed(),
            ..ArmPrompt::default()
        });

        assert!(first.text().contains(line));
        assert!(again.contains(line));
        assert!(!for_the_writer(Vec::new()).text().contains(STEPS_CHANGED));
    }

    #[test]
    fn the_story_in_the_prompt_is_one_that_tako_reads() {
        let (_, after) = TELL_THE_STORY.split_once("```yaml\n").unwrap();
        let (example, _) = after.split_once("```").unwrap();
        let nothing_to_hide: [&str; 0] = [];

        let story = StoryFile::parse(
            Path::new("story.yaml"),
            example.as_bytes(),
            &nothing_to_hide,
        );

        assert!(story.is_ok_and(|story| story != StoryFile::default()));
    }

    #[test]
    fn an_arm_leaves_a_part_only_when_its_told_how_big() {
        let size = "one function or one test";
        let leaves = ArmPrompt {
            leaves_a_part: Some(size),
            ..for_the_writer(Vec::new())
        };

        assert!(leaves.text().contains(size));
        assert!(leaves.text().contains("blank_leave"));
        assert!(!for_the_writer(Vec::new()).text().contains("blank_leave"));
    }
}
