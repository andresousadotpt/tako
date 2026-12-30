use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::agent::PermissionMode;

use super::path_forms;
use super::profile::{Deny, DenyFile, DenyPass, Escape};
use crate::rules::git;
use crate::rules::paths::PathBases;
use crate::rules::rule::{ANY, HostPattern, Pattern, Rule, RuleType, SUBDOMAINS};

const RULE_SLOT: &str = "{rule}";
const RULES_SLOT: &str = "{rules}";
const FILE_SLOT: &str = "{file}";
const FOLDER_SLOT: &str = "{folder}";
const DEFAULT_JOIN: &str = "\n";
const ANY_TOOL: &str = "*";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Delivery {
    pub meta: Map<String, Value>,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub file: Option<(PathBuf, String)>,
}

pub struct Denied<'a> {
    pub rules: &'a [Rule],
    pub types: &'a BTreeSet<RuleType>,
}

pub fn deliver(deny: &Deny, denied: &Denied, bases: &PathBases, temp: &Path) -> Delivery {
    let whole_tools = denied
        .types
        .iter()
        .flat_map(|rule_type| tools_of(deny, *rule_type).iter().cloned());
    let filled: Vec<String> = denied
        .rules
        .iter()
        .flat_map(|rule| fill_rule(deny, rule, bases))
        .chain(whole_tools)
        .collect();
    let is_always_sent = matches!(&deny.pass, DenyPass::File(file) if file.always);
    if filled.is_empty() && !is_always_sent {
        return Delivery::default();
    }
    let joined = || filled.join(deny.join.as_deref().unwrap_or(DEFAULT_JOIN));
    match &deny.pass {
        DenyPass::Meta(path) => Delivery {
            meta: meta_at(path, Value::from(filled.clone())),
            ..Delivery::default()
        },
        DenyPass::Arg(template) => Delivery {
            args: filled
                .iter()
                .map(|rule| template.replace(RULE_SLOT, rule))
                .collect(),
            ..Delivery::default()
        },
        DenyPass::Env(variables) => Delivery {
            env: variables
                .iter()
                .map(|(name, template)| (name.clone(), template.replace(RULES_SLOT, &joined())))
                .collect(),
            ..Delivery::default()
        },
        DenyPass::File(DenyFile {
            text, arg, name, ..
        }) => {
            let file = temp.join(name);
            let arg = arg
                .replace(FILE_SLOT, &file.to_string_lossy())
                .replace(FOLDER_SLOT, &temp.to_string_lossy());
            Delivery {
                args: vec![arg],
                file: Some((file, text.replace(RULES_SLOT, &joined()))),
                ..Delivery::default()
            }
        }
    }
}

pub fn missing_types(deny: Option<&Deny>, rules: &[Rule]) -> Vec<RuleType> {
    let used: BTreeSet<RuleType> = rules.iter().map(Rule::rule_type).collect();
    used.into_iter()
        .filter(|rule_type| deny.is_none_or(|deny| template(deny, *rule_type).is_none()))
        .collect()
}

pub fn warning(
    agent: &str,
    mode: Option<PermissionMode>,
    deny: Option<&Deny>,
    rules: &[Rule],
) -> Option<String> {
    let agent_doesnt_ask = matches!(
        mode,
        Some(PermissionMode::AutoReview | PermissionMode::FullAccess)
    );
    if !agent_doesnt_ask || rules.is_empty() {
        return None;
    }
    if deny.is_none() {
        return Some(format!("No deny rules reach {agent} in this mode."));
    }
    let names: Vec<String> = missing_types(deny, rules)
        .iter()
        .map(|rule_type| format!("`{}`", rule_type.name()))
        .collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(format!("Deny rules for {one} don't reach {agent}.")),
        many => Some(format!(
            "Deny rules for {} don't reach {agent}.",
            many.join(", ")
        )),
    }
}

fn tools_of(deny: &Deny, rule_type: RuleType) -> &[String] {
    match rule_type {
        RuleType::Run => &deny.tools.run,
        RuleType::Edit => &deny.tools.edit,
        RuleType::Read => &deny.tools.read,
        RuleType::Fetch => &deny.tools.fetch,
        RuleType::Mcp => &[],
    }
}

fn template(deny: &Deny, rule_type: RuleType) -> Option<&String> {
    match rule_type {
        RuleType::Run => deny.run.as_ref(),
        RuleType::Edit => deny.edit.as_ref(),
        RuleType::Read => deny.read.as_ref(),
        RuleType::Fetch => deny.fetch.as_ref(),
        RuleType::Mcp => deny.mcp.as_ref(),
    }
}

fn fill_rule(deny: &Deny, rule: &Rule, bases: &PathBases) -> Vec<String> {
    let template = match &rule.pattern {
        Pattern::Mcp(tool) if tool.tool.is_none() => deny.mcp_server.as_ref().or(deny.mcp.as_ref()),
        _ => template(deny, rule.rule_type()),
    };
    let Some(template) = template else {
        return Vec::new();
    };
    slot_values(deny, rule, bases)
        .into_iter()
        .filter_map(|values| fill(template, &values, deny.escape))
        .collect()
}

fn slot_values(deny: &Deny, rule: &Rule, bases: &PathBases) -> Vec<Vec<(&'static str, String)>> {
    match &rule.pattern {
        Pattern::Run(_) => std::iter::once(rule.body.clone())
            .chain(
                deny.run_any
                    .iter()
                    .flat_map(|any| git::rules_past_options(&rule.body, any)),
            )
            .map(|command| {
                let prefix = command.trim_end_matches(ANY).trim_end().to_string();
                vec![("{cmd}", command), ("{prefix}", prefix)]
            })
            .collect(),
        Pattern::Edit(pattern) | Pattern::Read(pattern) => bases
            .expand(pattern)
            .into_iter()
            .flat_map(|expanded| path_forms(deny, expanded.path, bases))
            .map(|path| {
                let regex = path_forms::regex_of(&path);
                vec![("{path}", path), ("{path_regex}", regex)]
            })
            .collect(),
        Pattern::Fetch(host) => vec![vec![("{host}", host_text(host))]],
        Pattern::Mcp(tool) => vec![vec![
            ("{srv}", tool.server.clone()),
            (
                "{tool}",
                tool.tool.clone().unwrap_or_else(|| ANY_TOOL.to_string()),
            ),
        ]],
    }
}

fn path_forms(deny: &Deny, path: String, bases: &PathBases) -> Vec<String> {
    if deny.no_globs {
        return path_forms::without_globs(&path).into_iter().collect();
    }
    match bases.roots.first() {
        Some(arms_folder) if deny.relative_paths => path_forms::forms_of(&path, arms_folder),
        _ => vec![path],
    }
}

fn host_text(host: &HostPattern) -> String {
    match host {
        HostPattern::Exact(name) => name.clone(),
        HostPattern::Subdomains(domain) => format!("{SUBDOMAINS}{domain}"),
    }
}

fn fill(template: &str, values: &[(&str, String)], escape: Option<Escape>) -> Option<String> {
    let mut filled = template.to_string();
    for (slot, value) in values {
        let escaped = match escape {
            Some(Escape::Json | Escape::Toml) => escaped(value),
            None if value.contains('\n') => {
                tracing::warn!(value, "a deny rule holds a new line, so tako left it out");
                return None;
            }
            None => value.clone(),
        };
        filled = filled.replace(slot, &escaped);
    }
    Some(filled)
}

fn escaped(value: &str) -> String {
    let quoted = Value::from(value).to_string();
    quoted[1..quoted.len() - 1].to_string()
}

fn meta_at(path: &str, value: Value) -> Map<String, Value> {
    let mut parts: Vec<&str> = path.split('.').collect();
    let last = parts.pop().unwrap_or_default();
    let leaf = Map::from_iter([(last.to_string(), value)]);
    parts.into_iter().rev().fold(leaf, |inner, part| {
        Map::from_iter([(part.to_string(), Value::Object(inner))])
    })
}

pub fn merge_meta(into: &mut Map<String, Value>, from: Map<String, Value>) {
    for (key, value) in from {
        match (into.get_mut(&key), value) {
            (Some(Value::Object(existing)), Value::Object(more)) => merge_meta(existing, more),
            (_, value) => {
                into.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::agents::profile::{self, WholeTools};
    use crate::agents::shipped::SHIPPED;
    use crate::rules::rule::parse;

    fn deliver_rules(deny: &Deny, rules: &[Rule], bases: &PathBases, temp: &Path) -> Delivery {
        let denied = Denied {
            rules,
            types: &BTreeSet::new(),
        };
        deliver(deny, &denied, bases, temp)
    }

    fn shipped(name: &str) -> Deny {
        let files = SHIPPED.iter().map(|shipped| shipped.profile);
        let file = files.into_iter().find(|file| file.name == name).unwrap();
        let profile = profile::parse(Path::new(file.name), file.text).unwrap();
        profile.deny.unwrap()
    }

    #[test]
    fn a_denied_type_hides_every_tool_that_does_the_same_job() {
        let denied = Denied {
            rules: &rules(&["run(git push *)"]),
            types: &BTreeSet::from([RuleType::Run, RuleType::Fetch, RuleType::Mcp]),
        };
        let delivery = deliver(
            &shipped("claude-code.yaml"),
            &denied,
            &bases(),
            Path::new("/tmp/arm"),
        );
        let sent = delivery.meta["claudeCode"]["options"]["disallowedTools"].clone();
        let sent: Vec<String> = serde_json::from_value(sent).unwrap();
        assert!(sent.contains(&"Bash(git push *)".to_string()));
        for tool in ["Bash", "PowerShell", "Monitor", "WebFetch", "WebSearch"] {
            assert!(sent.contains(&tool.to_string()), "{tool} still works");
        }
        assert!(!sent.contains(&"Read".to_string()));
        assert!(!sent.iter().any(|rule| rule.starts_with("mcp__")));
    }

    #[test]
    fn opencode_gets_each_path_the_way_it_names_files() {
        let list = rules(&["run(git push *)", "read(.env)", "fetch(*.example.com)"]);
        let types = BTreeSet::from([RuleType::Fetch]);
        let denied = Denied {
            rules: &list,
            types: &types,
        };
        let delivery = deliver(
            &shipped("opencode.yaml"),
            &denied,
            &bases(),
            Path::new("/tmp/arm"),
        );
        let (name, text) = &delivery.env[0];
        assert_eq!(name, "OPENCODE_CONFIG_CONTENT");
        let sent: Value = serde_json::from_str(text).unwrap();
        let resources: Vec<&str> = sent["policies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|policy| {
                assert_eq!(policy["action"], "tool.use");
                assert_eq!(policy["effect"], "deny");
                policy["resource"].as_str().unwrap()
            })
            .collect();
        assert_eq!(
            resources,
            [
                "shell:git push *",
                "shell:git -* push",
                "shell:git -* push *",
                "read:/work/tree/**/.env",
                "read:/work/tree/.env",
                "read:**/.env",
                "read:.env",
                "read:/code/api/**/.env",
                "read:/code/api/.env",
                "webfetch:*://*.example.com*",
                "webfetch:*",
                "websearch:*",
                "browser*",
            ]
        );
    }

    fn sent_by(name: &str, list: &[&str], types: BTreeSet<RuleType>) -> Delivery {
        let denied = Denied {
            rules: &rules(list),
            types: &types,
        };
        deliver(&shipped(name), &denied, &bases(), Path::new("/tmp/arm"))
    }

    #[test]
    fn copilot_gets_a_flag_for_each_rule() {
        let list = [
            "run(git push *)",
            "run(npm publish)",
            "edit(prices.ts)",
            "fetch(*.example.com)",
            "mcp(linear/delete_issue)",
            "mcp(slack/*)",
        ];
        let sent = sent_by(
            "github-copilot.yaml",
            &list,
            BTreeSet::from([RuleType::Read]),
        );
        assert_eq!(
            sent.args,
            [
                "--deny-tool=shell(git push:*)",
                "--deny-tool=shell(npm publish:*)",
                "--deny-tool=write(/work/tree/**/prices.ts)",
                "--deny-tool=write(/code/api/**/prices.ts)",
                "--deny-url=*.example.com",
                "--deny-tool=linear(delete_issue)",
                "--deny-tool=slack",
                "--deny-tool=read",
            ]
        );
    }

    #[test]
    fn antigravity_gets_settings_of_its_own_even_with_no_rules() {
        let settings = |delivery: Delivery| -> Value {
            let (file, text) = delivery.file.unwrap();
            assert_eq!(file, Path::new("/tmp/arm/settings.json"));
            let argument = delivery.args[0].strip_prefix("--cli_dir_name=");
            assert!(argument.unwrap().ends_with("/../tmp/arm"));
            serde_json::from_str(&text).unwrap()
        };
        let none = settings(sent_by("antigravity.yaml", &[], BTreeSet::new()));
        assert_eq!(none["toolPermission"], "request-review");
        assert_eq!(none["permissions"]["deny"], json!([]));
        let list = [
            "run(git push *)",
            "read(.env)",
            "read(*.pem)",
            "read(/keys/**)",
            "mcp(slack/*)",
        ];
        let some = settings(sent_by("antigravity.yaml", &list, BTreeSet::new()));
        assert_eq!(
            some["permissions"]["deny"],
            json!([
                "command(git push)",
                "read_file(/work/tree/.env)",
                "read_file(/code/api/.env)",
                "read_file(/keys)",
                "mcp(slack/*)",
            ])
        );
    }

    #[test]
    fn gemini_gets_a_policy_file_that_parses() {
        let list = ["run(git push *)", "edit(prices.ts)", "mcp(slack/*)"];
        let sent = sent_by("gemini.yaml", &list, BTreeSet::from([RuleType::Fetch]));
        assert_eq!(sent.args, ["--policy=/tmp/arm/deny.toml"]);
        let (_, text) = sent.file.unwrap();
        let policy: toml::Value = toml::from_str(&text).unwrap();
        let sent = policy["rule"].as_array().unwrap();
        assert!(
            sent.iter()
                .all(|rule| rule["decision"].as_str() == Some("deny"))
        );
        assert_eq!(sent[0]["commandPrefix"].as_str(), Some("git push"));
        let patterns: Vec<&str> = sent
            .iter()
            .filter_map(|rule| rule.get("argsPattern")?.as_str())
            .collect();
        let denies = |path: &str| {
            let args = json!({ "content": "x", "file_path": path }).to_string();
            patterns
                .iter()
                .any(|pattern| regex::Regex::new(pattern).unwrap().is_match(&args))
        };
        assert!(denies("prices.ts") && denies("a/prices.ts"));
        assert!(denies("/work/tree/a/prices.ts") && denies("/work/tree/prices.ts"));
        assert!(!denies("oprices.ts") && !denies("prices.tsx"));
    }

    fn claude_code() -> Deny {
        Deny {
            pass: DenyPass::Meta("claudeCode.options.disallowedTools".to_string()),
            join: None,
            escape: None,
            relative_paths: false,
            run: Some("Bash({cmd})".to_string()),
            run_any: None,
            edit: Some("Edit(/{path})".to_string()),
            read: Some("Read(/{path})".to_string()),
            fetch: Some("WebFetch(domain:{host})".to_string()),
            tools: WholeTools::default(),
            mcp: Some("mcp__{srv}__{tool}".to_string()),
            mcp_server: None,
            no_globs: false,
        }
    }

    fn bases() -> PathBases {
        PathBases {
            home: Some(PathBuf::from("/Users/example")),
            roots: vec![PathBuf::from("/work/tree"), PathBuf::from("/code/api")],
        }
    }

    fn rules(texts: &[&str]) -> Vec<Rule> {
        texts.iter().map(|text| parse(text).unwrap()).collect()
    }

    #[test]
    fn claude_code_gets_its_rules_in_meta() {
        let delivery = deliver_rules(
            &claude_code(),
            &rules(&[
                "run(git push *)",
                "read(~/.ssh/**)",
                "read(.env)",
                "fetch(*.example.com)",
                "mcp(linear/*)",
            ]),
            &bases(),
            Path::new("/tmp/arm"),
        );
        assert_eq!(
            Value::Object(delivery.meta),
            json!({"claudeCode": {"options": {"disallowedTools": [
                "Bash(git push *)",
                "Read(//Users/example/.ssh/**)",
                "Read(//work/tree/**/.env)",
                "Read(//code/api/**/.env)",
                "WebFetch(domain:*.example.com)",
                "mcp__linear__*",
            ]}}})
        );
    }

    #[test]
    fn git_rules_also_match_past_gits_options_where_the_agent_takes_any_text() {
        let run_rules = |run_any: Option<&str>| {
            let deny = Deny {
                run_any: run_any.map(str::to_string),
                ..claude_code()
            };
            let list = rules(&[
                "run(git push *)",
                "run(git reset --hard)",
                "run(git -C web push *)",
                "run(git *)",
                "run(gh *)",
            ]);
            let delivery = deliver_rules(&deny, &list, &bases(), Path::new("/tmp/arm"));
            delivery.meta["claudeCode"]["options"]["disallowedTools"].clone()
        };
        assert_eq!(
            run_rules(Some("*")),
            json!([
                "Bash(git push *)",
                "Bash(git -* push)",
                "Bash(git -* push *)",
                "Bash(git reset --hard)",
                "Bash(git -* reset --hard)",
                "Bash(git -C web push *)",
                "Bash(git *)",
                "Bash(gh *)",
            ])
        );
        assert_eq!(
            run_rules(None),
            json!([
                "Bash(git push *)",
                "Bash(git reset --hard)",
                "Bash(git -C web push *)",
                "Bash(git *)",
                "Bash(gh *)",
            ])
        );
    }

    #[test]
    fn claude_codes_profile_catches_a_push_past_gits_options() {
        let shipped = SHIPPED[0].profile;
        let profile = profile::parse(Path::new(shipped.name), shipped.text).unwrap();
        let delivery = deliver_rules(
            &profile.deny.unwrap(),
            &rules(&["run(git push *)"]),
            &bases(),
            Path::new("/tmp/arm"),
        );
        assert_eq!(
            delivery.meta["claudeCode"]["options"]["disallowedTools"],
            json!([
                "Bash(git push *)",
                "Bash(git -* push)",
                "Bash(git -* push *)"
            ])
        );
    }

    #[test]
    fn arg_env_and_file_forms_fill_their_templates() {
        let base = Deny {
            run: Some("shell({cmd})".to_string()),
            ..claude_code()
        };
        let two = rules(&["run(git push *)", "run(gh *)"]);
        let arg = deliver_rules(
            &Deny {
                pass: DenyPass::Arg("--deny-tool={rule}".to_string()),
                ..base.clone()
            },
            &two,
            &bases(),
            Path::new("/tmp/arm"),
        );
        assert_eq!(
            arg.args,
            ["--deny-tool=shell(git push *)", "--deny-tool=shell(gh *)"]
        );
        let env = deliver_rules(
            &Deny {
                pass: DenyPass::Env(BTreeMap::from([(
                    "RULES".to_string(),
                    "[{rules}]".to_string(),
                )])),
                join: Some(",".to_string()),
                ..base.clone()
            },
            &two,
            &bases(),
            Path::new("/tmp/arm"),
        );
        assert_eq!(
            env.env,
            [(
                "RULES".to_string(),
                "[shell(git push *),shell(gh *)]".to_string()
            )]
        );
        let file = deliver_rules(
            &Deny {
                pass: DenyPass::File(DenyFile {
                    text: "{rules}\n".to_string(),
                    arg: "--policy={file}".to_string(),
                    name: "deny".to_string(),
                    always: false,
                }),
                ..base
            },
            &two,
            &bases(),
            Path::new("/tmp/arm"),
        );
        assert_eq!(file.args, ["--policy=/tmp/arm/deny"]);
        assert_eq!(
            file.file,
            Some((
                PathBuf::from("/tmp/arm/deny"),
                "shell(git push *)\nshell(gh *)\n".to_string()
            ))
        );
    }

    #[test]
    fn json_escape_keeps_quotes_inside_their_string() {
        let deny = Deny {
            escape: Some(Escape::Json),
            run: Some("{\"cmd\":\"{cmd}\"}".to_string()),
            ..claude_code()
        };
        let delivery = deliver_rules(
            &deny,
            &rules(&["run(echo \"a\\\\b\" *)"]),
            &bases(),
            Path::new("/t"),
        );
        assert_eq!(
            delivery.meta["claudeCode"]["options"]["disallowedTools"],
            json!(["{\"cmd\":\"echo \\\"a\\\\\\\\b\\\" *\"}"])
        );
    }

    #[test]
    fn a_type_with_no_template_is_left_out_and_named() {
        let deny = Deny {
            fetch: None,
            ..claude_code()
        };
        let list = rules(&["run(gh *)", "fetch(example.com)"]);
        assert_eq!(missing_types(Some(&deny), &list), [RuleType::Fetch]);
        assert_eq!(
            warning(
                "claude-code",
                Some(PermissionMode::FullAccess),
                Some(&deny),
                &list
            ),
            Some("Deny rules for `fetch` don't reach claude-code.".to_string())
        );
    }

    #[test]
    fn no_deny_field_warns_only_where_the_agent_doesnt_ask() {
        let list = rules(&["run(gh *)"]);
        assert_eq!(
            warning("codex", Some(PermissionMode::AutoReview), None, &list),
            Some("No deny rules reach codex in this mode.".to_string())
        );
        assert_eq!(
            warning("codex", Some(PermissionMode::AcceptEdits), None, &list),
            None
        );
    }

    #[test]
    fn merges_meta_without_losing_keys() {
        let mut into = meta_at("claudeCode.options.sandbox", json!({"enabled": true}));
        merge_meta(
            &mut into,
            meta_at("claudeCode.options.disallowedTools", json!(["x"])),
        );
        assert_eq!(
            Value::Object(into),
            json!({"claudeCode": {"options": {"sandbox": {"enabled": true}, "disallowedTools": ["x"]}}})
        );
    }
}
