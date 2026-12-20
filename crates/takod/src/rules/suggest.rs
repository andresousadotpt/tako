use std::path::{Path, PathBuf};

use super::action::Action;
use super::set::RuleSet;
use super::shell::{self, Split};

const ANY_AFTER: &str = "*";

pub fn suggested_rules(actions: &[Action], rules: &RuleSet, roots: &[PathBuf]) -> Vec<String> {
    let mut suggested: Vec<String> = Vec::new();
    for rule in actions
        .iter()
        .flat_map(|action| rules_for(action, rules, roots))
    {
        if !suggested.contains(&rule) {
            suggested.push(rule);
        }
    }
    suggested
}

fn rules_for(action: &Action, rules: &RuleSet, roots: &[PathBuf]) -> Vec<String> {
    if let Action::Run(line) = action {
        return command_rules(line, rules);
    }
    if rules.allows(action) {
        return Vec::new();
    }
    let rule = match action {
        Action::Edit(path) => format!("edit({})", path_pattern(path, roots)),
        Action::Read(path) => format!("read({})", path_pattern(path, roots)),
        Action::Fetch(host) => format!("fetch({host})"),
        Action::Mcp { server, tool } => format!("mcp({server}/{tool})"),
        Action::Run(_) | Action::ModeChange | Action::Unknown => return Vec::new(),
    };
    vec![rule]
}

fn command_rules(line: &str, rules: &RuleSet) -> Vec<String> {
    let Split::Commands(commands) = shell::split(line) else {
        return Vec::new();
    };
    commands
        .iter()
        .filter(|command| !rules.allows_command(command))
        .map(|command| command_rule(command))
        .collect()
}

fn command_rule(command: &[String]) -> String {
    let program = command.iter().take(1);
    let next_word = command.get(1).filter(|word| !word.starts_with('-'));
    let words: Vec<&str> = program.chain(next_word).map(String::as_str).collect();
    format!("run({} {ANY_AFTER})", shell::join(&words))
}

fn path_pattern(path: &Path, roots: &[PathBuf]) -> String {
    let shown = roots
        .iter()
        .find_map(|root| path.strip_prefix(root).ok())
        .filter(|relative| !relative.as_os_str().is_empty())
        .unwrap_or(path);
    globset::escape(&shown.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::rule::RuleScope;

    use super::*;
    use crate::rules::paths::PathBases;
    use crate::rules::rule;
    use crate::rules::scope::{self, Source};

    fn root() -> PathBuf {
        PathBuf::from("/work/tree")
    }

    fn rules_allowing(allow: &[&str]) -> RuleSet {
        let merged = scope::merge(&[
            scope::shipped(),
            Source {
                scope: RuleScope::Global,
                file: None,
                lists: json!({ "allow": allow }),
            },
        ]);
        let bases = PathBases {
            home: None,
            roots: vec![root()],
        };
        RuleSet::compile(&merged, &bases)
    }

    fn suggested(action: Action, allow: &[&str]) -> Vec<String> {
        suggested_rules(&[action], &rules_allowing(allow), &[root()])
    }

    fn run(line: &str) -> Action {
        Action::Run(line.to_string())
    }

    #[test]
    fn a_command_gets_its_program_and_next_word() {
        assert_eq!(suggested(run("npm test sync"), &[]), ["run(npm test *)"]);
    }

    #[test]
    fn an_option_after_the_program_is_left_out() {
        assert_eq!(suggested(run("ls -la src"), &[]), ["run(ls *)"]);
    }

    #[test]
    fn a_compound_command_gets_one_rule_per_part_no_rule_allows() {
        let line = "npm test && cargo fmt --check && git status";
        assert_eq!(
            suggested(run(line), &["run(npm test *)"]),
            ["run(cargo fmt *)", "run(git status *)"]
        );
    }

    #[test]
    fn a_command_the_shell_splitter_gives_up_on_gets_no_rule() {
        assert!(suggested(run("eval \"$(foo)\""), &[]).is_empty());
    }

    #[test]
    fn a_word_with_spaces_stays_one_word() {
        let rule = &suggested(run("echo 'hello there'"), &[])[0];
        assert_eq!(rule, "run(echo 'hello there' *)");
        assert!(rule::parse(rule).is_ok());
    }

    #[test]
    fn a_path_in_the_repo_is_relative() {
        let edit = Action::Edit(root().join("src/lib.rs"));
        assert_eq!(suggested(edit, &[]), ["edit(src/lib.rs)"]);
    }

    #[test]
    fn a_path_outside_the_repo_stays_absolute() {
        let read = Action::Read(PathBuf::from("/etc/hosts"));
        assert_eq!(suggested(read, &[]), ["read(/etc/hosts)"]);
    }

    #[test]
    fn an_allowed_path_gets_no_rule() {
        let read = Action::Read(root().join("src/lib.rs"));
        assert!(suggested(read, &["read(src/**)"]).is_empty());
    }

    #[test]
    fn a_fetch_gets_its_host_and_a_tool_its_server() {
        assert_eq!(
            suggested(Action::Fetch("example.com".to_string()), &[]),
            ["fetch(example.com)"]
        );
        let tool = Action::Mcp {
            server: "linear".to_string(),
            tool: "list_issues".to_string(),
        };
        assert_eq!(suggested(tool, &[]), ["mcp(linear/list_issues)"]);
    }

    #[test]
    fn the_same_rule_shows_once() {
        let actions = [run("npm test a"), run("npm test b")];
        let rules = suggested_rules(&actions, &rules_allowing(&[]), &[root()]);
        assert_eq!(rules, ["run(npm test *)"]);
    }

    #[test]
    fn every_suggested_rule_parses() {
        let actions = [
            run("npm test && ls -la"),
            Action::Edit(root().join("src/a[1].rs")),
            Action::Fetch("example.com".to_string()),
        ];
        for text in suggested_rules(&actions, &rules_allowing(&[]), &[root()]) {
            assert!(rule::parse(&text).is_ok(), "{text}");
        }
    }
}
