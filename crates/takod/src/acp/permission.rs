use std::sync::Arc;

use agent_client_protocol::v1::schema::{
    PermissionOptionId, PermissionOptionKind, RequestPermissionRequest,
};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;

use super::request;
use crate::agents::profile::Answers;
use crate::agents::requests::Requests;
use crate::rules::action::Action;
use crate::rules::own_edits::OwnEdits;
use crate::rules::set::only_uses_takos_own_tools;
use crate::rules::{RuleSet, Verdict};

#[derive(Debug, Clone)]
pub struct ArmContext {
    pub arm: ArmId,
    pub mode: Option<PermissionMode>,
    pub answers: Answers,
    pub own_edits: OwnEdits,
    pub rules: Arc<RuleSet>,
    pub requests: Option<Requests>,
    pub unattended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Answer(PermissionOptionId),
    Ask,
    Cancel,
}

pub trait PermissionGate: Send + Sync {
    fn decide(&self, arm: &ArmContext, request: &RequestPermissionRequest) -> Decision;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RuleGate;

impl PermissionGate for RuleGate {
    fn decide(&self, arm: &ArmContext, request: &RequestPermissionRequest) -> Decision {
        let actions = actions(arm, request);
        if arm.answers == Answers::RefuseAll && !only_uses_takos_own_tools(&actions) {
            return reject(arm, request);
        }
        match verdict(arm, &actions) {
            Verdict::Deny(rule) => {
                tracing::info!(arm = %arm.arm.0, rule, "a deny rule refused a request");
                reject(arm, request)
            }
            Verdict::Allow => allow(arm, request),
            Verdict::NotCovered if allows_edits(arm, &actions) => allow(arm, request),
            Verdict::Ask(_) | Verdict::NotCovered => ask(arm, request),
        }
    }
}

fn allows_edits(arm: &ArmContext, actions: &[Action]) -> bool {
    arm.answers == Answers::AllowEdits && arm.own_edits.cover(actions)
}

fn actions(arm: &ArmContext, request: &RequestPermissionRequest) -> Vec<Action> {
    let tool_call = serde_json::to_value(&request.tool_call).unwrap_or_default();
    request::actions(&tool_call, arm.requests.as_ref())
}

fn verdict(arm: &ArmContext, actions: &[Action]) -> Verdict {
    let read_only = arm.mode == Some(PermissionMode::ReadOnly);
    arm.rules.verdict(actions, read_only)
}

fn allow(arm: &ArmContext, request: &RequestPermissionRequest) -> Decision {
    match option_of(request, &[PermissionOptionKind::AllowOnce]) {
        Some(option) => Decision::Answer(option),
        None => ask(arm, request),
    }
}

fn ask(arm: &ArmContext, request: &RequestPermissionRequest) -> Decision {
    if arm.unattended {
        reject(arm, request)
    } else {
        Decision::Ask
    }
}

fn reject(arm: &ArmContext, request: &RequestPermissionRequest) -> Decision {
    let kinds = [
        PermissionOptionKind::RejectOnce,
        PermissionOptionKind::RejectAlways,
    ];
    match option_of(request, &kinds) {
        Some(option) => Decision::Answer(option),
        None if arm.unattended => Decision::Cancel,
        None => Decision::Ask,
    }
}

fn option_of(
    request: &RequestPermissionRequest,
    kinds: &[PermissionOptionKind],
) -> Option<PermissionOptionId> {
    kinds.iter().find_map(|kind| {
        request
            .options
            .iter()
            .find(|option| option.kind == *kind)
            .map(|option| option.option_id.clone())
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use agent_client_protocol::v1::schema::{
        PermissionOption, ToolCallLocation, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
    };
    use serde_json::json;
    use tako_protocol::rule::RuleScope;

    use super::*;
    use crate::agents::requests::McpRequests;
    use crate::rules::paths::{self, PathBases};
    use crate::rules::scope::{self, Source};

    const ALL_OPTIONS: [(&str, PermissionOptionKind); 4] = [
        ("yes", PermissionOptionKind::AllowOnce),
        ("yes-always", PermissionOptionKind::AllowAlways),
        ("no", PermissionOptionKind::RejectOnce),
        ("no-always", PermissionOptionKind::RejectAlways),
    ];

    fn command_request(
        command: &str,
        options: &[(&str, PermissionOptionKind)],
    ) -> RequestPermissionRequest {
        let options = options
            .iter()
            .map(|(id, kind)| PermissionOption::new(id.to_string(), id.to_string(), *kind))
            .collect();
        let fields = ToolCallUpdateFields::new()
            .kind(ToolKind::Execute)
            .raw_input(json!({"command": command}));
        RequestPermissionRequest::new("s", ToolCallUpdate::new("run-1", fields), options)
    }

    fn rules() -> Arc<RuleSet> {
        let merged = scope::merge(&[
            scope::shipped(),
            Source {
                scope: RuleScope::Global,
                file: None,
                lists: json!({"allow": ["run(npm test *)", "read(**)"]}),
            },
        ]);
        let bases = PathBases {
            home: None,
            roots: vec![PathBuf::from("/work")],
        };
        Arc::new(RuleSet::compile(&merged, &bases))
    }

    fn arm(mode: PermissionMode) -> ArmContext {
        ArmContext {
            arm: ArmId("codex-1".to_string()),
            mode: Some(mode),
            answers: Answers::FromRules,
            own_edits: OwnEdits::default(),
            rules: rules(),
            requests: Some(Requests {
                command: vec!["/rawInput/command".to_string()],
                ..Requests::default()
            }),
            unattended: false,
        }
    }

    fn bot() -> ArmContext {
        ArmContext {
            unattended: true,
            ..arm(PermissionMode::Ask)
        }
    }

    fn answer(id: &str) -> Decision {
        Decision::Answer(PermissionOptionId::new(id.to_string()))
    }

    #[test]
    fn answers_from_rules_in_every_mode_but_read_only() {
        let modes = [
            PermissionMode::Ask,
            PermissionMode::AcceptEdits,
            PermissionMode::AutoReview,
            PermissionMode::FullAccess,
        ];
        for mode in modes {
            let arm = arm(mode);
            let decide = |command| RuleGate.decide(&arm, &command_request(command, &ALL_OPTIONS));
            assert_eq!(decide("npm test"), answer("yes"), "{mode:?}");
            assert_eq!(decide("git push origin main"), answer("no"), "{mode:?}");
            assert_eq!(decide("cargo fmt"), Decision::Ask, "{mode:?}");
        }
    }

    #[test]
    fn read_only_asks_about_a_command_that_an_allow_rule_covers() {
        let request = command_request("npm test", &ALL_OPTIONS);
        assert_eq!(
            RuleGate.decide(&arm(PermissionMode::ReadOnly), &request),
            Decision::Ask
        );
    }

    #[test]
    fn refuse_all_rejects_even_what_rules_allow() {
        let arm = ArmContext {
            answers: Answers::RefuseAll,
            ..arm(PermissionMode::ReadOnly)
        };
        let request = command_request("npm test", &ALL_OPTIONS);
        assert_eq!(RuleGate.decide(&arm, &request), answer("no"));
    }

    fn edit_request(path: &Path) -> RequestPermissionRequest {
        let mut request = command_request("unused", &ALL_OPTIONS);
        request.tool_call.fields = ToolCallUpdateFields::new()
            .kind(ToolKind::Edit)
            .locations(vec![ToolCallLocation::new(path)]);
        request
    }

    #[test]
    fn tako_allows_edits_in_the_folder_after_your_rules() {
        let folder = tempfile::tempdir().unwrap();
        let bases = PathBases {
            home: None,
            roots: vec![paths::resolve(folder.path())],
        };
        let merged = scope::merge(&[Source {
            scope: RuleScope::Global,
            file: None,
            lists: json!({"ask": ["edit(asks.ts)"], "deny": ["edit(prices.ts)"]}),
        }]);
        let arm = |answers| ArmContext {
            answers,
            own_edits: OwnEdits::inside(folder.path(), [".agents".to_string()]),
            rules: Arc::new(RuleSet::compile(&merged, &bases)),
            ..arm(PermissionMode::AcceptEdits)
        };
        let decide = |answers, name: &str| {
            RuleGate.decide(&arm(answers), &edit_request(&folder.path().join(name)))
        };
        assert_eq!(decide(Answers::AllowEdits, "note.ts"), answer("yes"));
        assert_eq!(decide(Answers::AllowEdits, "a/prices.ts"), answer("no"));
        assert_eq!(decide(Answers::AllowEdits, "asks.ts"), Decision::Ask);
        assert_eq!(decide(Answers::AllowEdits, ".agents/x.md"), Decision::Ask);
        assert_eq!(decide(Answers::AllowEdits, "../note.ts"), Decision::Ask);
        assert_eq!(decide(Answers::FromRules, "note.ts"), Decision::Ask);
        let command = command_request("touch note.ts", &ALL_OPTIONS);
        assert_eq!(
            RuleGate.decide(&arm(Answers::AllowEdits), &command),
            Decision::Ask
        );
    }

    #[test]
    fn an_arm_that_only_reads_can_still_use_takos_own_tools() {
        let arm = ArmContext {
            answers: Answers::RefuseAll,
            requests: Some(Requests {
                mcp: Some(McpRequests {
                    server: Some("/rawInput/server".to_string()),
                    tool: Some("/rawInput/tool".to_string()),
                    ..McpRequests::default()
                }),
                ..Requests::default()
            }),
            ..arm(PermissionMode::ReadOnly)
        };
        let decide = |tool: &str| {
            let options = ALL_OPTIONS
                .iter()
                .map(|(id, kind)| PermissionOption::new(id.to_string(), id.to_string(), *kind))
                .collect();
            let fields =
                ToolCallUpdateFields::new().raw_input(json!({"server": "tako", "tool": tool}));
            let call = ToolCallUpdate::new("mcp-1", fields);
            RuleGate.decide(&arm, &RequestPermissionRequest::new("s", call, options))
        };
        for tool in [
            "step_add",
            "result_set",
            "concept_tag",
            "question_ask",
            "guess_judge",
            "evidence_add",
            "blank_leave",
            "item_add",
            "search",
            "read",
            "history",
            "learner_get",
        ] {
            assert_eq!(decide(tool), answer("yes"), "{tool}");
        }
        assert_eq!(decide("memory_forget"), answer("no"));
    }

    #[test]
    fn with_no_reject_once_it_picks_reject_always() {
        let options = [
            ("yes", PermissionOptionKind::AllowOnce),
            ("no-always", PermissionOptionKind::RejectAlways),
        ];
        let request = command_request("git push", &options);
        assert_eq!(
            RuleGate.decide(&arm(PermissionMode::Ask), &request),
            answer("no-always")
        );
    }

    #[test]
    fn with_no_allow_once_it_asks() {
        let options = [
            ("yes-always", PermissionOptionKind::AllowAlways),
            ("no", PermissionOptionKind::RejectOnce),
        ];
        let request = command_request("npm test", &options);
        assert_eq!(
            RuleGate.decide(&arm(PermissionMode::Ask), &request),
            Decision::Ask
        );
    }

    #[test]
    fn a_bot_never_gets_ask() {
        let decide = |command, options: &[(&str, PermissionOptionKind)]| {
            RuleGate.decide(&bot(), &command_request(command, options))
        };
        assert_eq!(decide("npm test", &ALL_OPTIONS), answer("yes"));
        assert_eq!(decide("cargo fmt", &ALL_OPTIONS), answer("no"));
        assert_eq!(
            decide("cargo fmt", &[("yes", PermissionOptionKind::AllowOnce)]),
            Decision::Cancel
        );
    }

    #[test]
    fn a_request_with_no_command_field_asks() {
        let arm = ArmContext {
            requests: None,
            ..arm(PermissionMode::Ask)
        };
        let request = command_request("npm test", &ALL_OPTIONS);
        assert_eq!(RuleGate.decide(&arm, &request), Decision::Ask);
    }
}
