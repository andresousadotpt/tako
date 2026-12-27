use serde_json::json;

use super::*;

const ROLLBACK_CHECK: &str = "---
name: rollback-check
shown_name: Rollback check
tools: [read]
model:
    agent: claude-code
    name: sonnet
    effort: low
stage: review
when:
    changes: [migrations/**]
---

Every migration needs a down step. List any that don't.
";

fn markdown(text: &str) -> Result<Arm, FileError> {
    parse(Path::new("rollback-check.md"), text)
}

fn yaml(fields: &str) -> Result<Arm, FileError> {
    let text = format!("name: reviewer\nprompt: Review the diff.\n{fields}");
    parse(Path::new("reviewer.yaml"), &text)
}

fn mistake(fields: &str) -> (Option<u64>, String) {
    let error = yaml(fields).unwrap_err();
    (error.line, error.message)
}

#[test]
fn reads_the_example_of_adr_0024() {
    let arm = markdown(ROLLBACK_CHECK).unwrap();
    assert_eq!(
        arm,
        Arm {
            name: "rollback-check".to_string(),
            shown_name: Some("Rollback check".to_string()),
            tools: BTreeSet::from([ArmTool::Read]),
            permissions: Value::Null,
            model: Some(ModelSetting {
                agent: Some("claude-code".to_string()),
                name: Some("sonnet".to_string()),
                effort: Some("low".to_string()),
            }),
            replaces: None,
            stage: Some("review".to_string()),
            changes: vec!["migrations/**".to_string()],
            output: None,
            prompt: "Every migration needs a down step. List any that don't.".to_string(),
        }
    );
}

#[test]
fn reads_every_field_of_a_yaml_file() {
    let arm = yaml(
        "tools: [read, edit, run, fetch, mcp]\npermissions:\n    allow: [run(cargo test *)]\n    deny: [read(.env)]\nreplaces: skeptic\noutput: plan\n",
    )
    .unwrap();
    assert_eq!(arm.tools.len(), 5);
    assert_eq!(arm.permissions["deny"], json!(["read(.env)"]));
    assert_eq!(arm.replaces.as_deref(), Some("skeptic"));
    assert_eq!(arm.output, Some(Output::Plan));
    assert_eq!(arm.prompt, "Review the diff.");
}

#[test]
fn an_arm_with_no_tools_field_only_reads() {
    assert_eq!(yaml("").unwrap().tools, BTreeSet::from([ArmTool::Read]));
    assert!(yaml("tools: []\n").unwrap().tools.is_empty());
}

#[test]
fn an_unknown_field_is_an_error_with_its_line() {
    assert_eq!(
        mistake("tool: [read]\n"),
        (
            Some(3),
            "\"tool\" isn't a field of an arm file. Did you mean \"tools\"?".to_string()
        )
    );
    assert_eq!(
        mistake("budget: 5\n").1,
        "\"budget\" isn't a field of an arm file. If the file needs a newer tako, update tako."
    );
    assert_eq!(
        mistake("model:\n    name: sonnet\n    efort: low\n"),
        (
            Some(5),
            "\"efort\" isn't a field of a model setting. Did you mean \"effort\"?".to_string()
        )
    );
}

#[test]
fn a_line_in_a_markdown_file_counts_the_opening_marker() {
    let error = markdown("---\nname: rollback-check\ntool: [read]\n---\nCheck.\n").unwrap_err();
    assert_eq!(error.line, Some(3));
    let error = markdown("---\nname: rollback-check\ntools: [search]\n---\nCheck.\n").unwrap_err();
    assert_eq!(error.line, Some(3));
}

#[test]
fn a_wrong_value_is_an_error_with_its_line() {
    let long_name = format!("shown_name: {}\n", "a".repeat(41));
    for (fields, says) in [
        ("shown_name: ''\n", "shown_name is empty"),
        (long_name.as_str(), "over 40 characters"),
        ("shown_name: \"a\\u202Eb\"\n", "can't see"),
        ("shown_name: \"a\\nb\"\n", "can't see"),
        ("replaces: reviewer\n", "can't replace itself"),
        ("replaces: The Skeptic\n", "isn't a name"),
        ("stage: predict\n", "tako runs the predict stage itself"),
        ("when: { changes: [] }\n", "needs a file pattern"),
        ("when: { changes: ['a[' ] }\n", "isn't a file pattern"),
        ("permissions: { drop: [run(*)] }\n", "drop"),
        ("permissions: { allow: [exec(ls)] }\n", "exec(ls): "),
        ("permissions: []\n", "Permission rules must hold"),
    ] {
        let (line, message) = mistake(fields);
        assert!(message.contains(says), "{fields}: {message}");
        assert_eq!(line, Some(3), "{fields}");
    }
}

#[test]
fn the_name_must_match_the_file() {
    let error = parse(Path::new("rust.yaml"), "name: reviewer\nprompt: Review.\n").unwrap_err();
    assert_eq!(error.line, Some(1));
    assert!(error.message.contains("They must match"));
}

#[test]
fn every_arm_needs_a_prompt() {
    let no_prompt = parse(Path::new("reviewer.yaml"), "name: reviewer\n").unwrap_err();
    assert!(no_prompt.message.contains("needs a prompt"));
    let no_body = markdown("---\nname: rollback-check\n---\n\n").unwrap_err();
    assert!(no_body.message.contains("under the frontmatter"));
    let twice = markdown("---\nname: rollback-check\nprompt: Hi.\n---\nCheck.\n").unwrap_err();
    assert_eq!(twice.line, Some(3));
}

#[test]
fn a_file_that_isnt_an_arm_says_so() {
    assert!(
        markdown("# Notes\n")
            .unwrap_err()
            .message
            .contains("no frontmatter")
    );
    let empty = parse(Path::new("reviewer.yaml"), "").unwrap_err();
    assert!(empty.message.contains("isn't an arm file"), "{empty:?}");
}

#[test]
fn a_common_mistake_has_a_plain_message() {
    for (fields, says) in [
        ("tools: read\n", "tools must be a list, like [read, run]."),
        (
            "tools: [search]\n",
            "\"search\" isn't a tool. Use read, edit, run, fetch, or mcp.",
        ),
        (
            "model: sonnet\n",
            "model must be a block with agent, name, or effort.",
        ),
        ("when: migrations\n", "when must be a block with changes."),
        (
            "when: { change: [a] }\n",
            "\"change\" isn't a field of when. Did you mean \"changes\"?",
        ),
    ] {
        assert_eq!(mistake(fields), (Some(3), says.to_string()));
    }
    let no_name = parse(Path::new("reviewer.yaml"), "prompt: Hi.\n").unwrap_err();
    assert_eq!(
        no_name.message,
        "The arm needs a name, like name: reviewer."
    );
}
