use std::path::{Path, PathBuf};
use std::sync::Arc;

use agent_client_protocol::v1::schema::{PermissionOptionKind, RequestPermissionRequest};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::bot::Refusal;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::limits::Limits;
use super::modes::ArmModes;
use super::permissions::AlwaysAllow;
use super::runner::ArmSpec;
use crate::acp::permission::{ArmContext, Decision, PermissionGate, RuleGate};
use crate::acp::request;
use crate::agents::deny::{self, Delivery, Denied};
use crate::agents::profile::Deny;
use crate::agents::requests::Requests;
use crate::bots::record::Setup;
use crate::daemon::Daemon;
use crate::notes::title::cut;
use crate::rules::load::{self, Own, RuleCache};
use crate::rules::own_edits::OwnEdits;
use crate::rules::paths::PathBases;
use crate::rules::suggest;
use crate::rules::{RuleSet, Verdict};

const A_TOOL: &str = "a tool";
const LONGEST_REFUSAL: usize = 300;

pub struct ArmGate {
    arm: ArmId,
    session: SessionId,
    shown_name: String,
    repo: RepoId,
    worktree: PathBuf,
    requests: Option<Requests>,
    deny: Option<Deny>,
    limits: Option<Limits>,
    bot: Option<Setup>,
    cache: RuleCache,
    is_unattended: bool,
}

impl ArmGate {
    pub fn new(spec: &ArmSpec, worktree: &Path) -> ArmGate {
        ArmGate {
            arm: spec.arm.clone(),
            session: spec.session.clone(),
            shown_name: spec.shown_name.clone(),
            repo: spec.repo.clone(),
            worktree: worktree.to_path_buf(),
            requests: spec.requests.clone(),
            deny: spec.deny.clone(),
            limits: spec.limits.clone(),
            bot: spec.bot.as_ref().map(|bot| bot.setup.clone()),
            cache: RuleCache::default(),
            is_unattended: spec.bot.is_some(),
        }
    }

    pub fn with_nobody_there(self) -> ArmGate {
        ArmGate {
            is_unattended: true,
            ..self
        }
    }

    pub fn decide(
        &self,
        daemon: &Daemon,
        modes: &ArmModes,
        request: &RequestPermissionRequest,
    ) -> Decision {
        let context = ArmContext {
            arm: self.arm.clone(),
            mode: modes.mode(),
            answers: modes.answers(),
            own_edits: self.own_edits(daemon),
            rules: self.rules(daemon),
            requests: self.requests.clone(),
            unattended: self.is_unattended,
        };
        RuleGate.decide(&context, request)
    }

    fn own_edits(&self, daemon: &Daemon) -> OwnEdits {
        let configs = daemon.agents().repo_config();
        let protected = configs.into_iter().flat_map(|agent| agent.paths);
        OwnEdits::inside(&self.worktree, protected)
    }

    pub fn always_allow(&self, daemon: &Daemon, request: &RequestPermissionRequest) -> AlwaysAllow {
        let tool_call = serde_json::to_value(&request.tool_call).unwrap_or_default();
        let actions = request::actions(&tool_call, self.requests.as_ref());
        let roots = self.bases(daemon).roots;
        AlwaysAllow {
            suggested: suggest::suggested_rules(&actions, &self.rules(daemon), &roots),
            repo_folder: self.trusted_repo_folder(daemon),
        }
    }

    pub fn refusal(
        &self,
        daemon: &Daemon,
        modes: &ArmModes,
        request: &RequestPermissionRequest,
        decision: &Decision,
    ) -> Option<Refusal> {
        if self.bot.is_none() || !is_refused(request, decision) {
            return None;
        }
        let tool_call = serde_json::to_value(&request.tool_call).unwrap_or_default();
        let requests = self.requests.as_ref();
        let actions = request::actions(&tool_call, requests);
        let rules = self.rules(daemon);
        let read_only = modes.mode() == Some(PermissionMode::ReadOnly);
        let is_denied = matches!(rules.verdict(&actions, read_only), Verdict::Deny(_));
        let allowed_by = if is_denied || read_only {
            Vec::new()
        } else {
            suggest::suggested_rules(&actions, &rules, &self.bases(daemon).roots)
        };
        let what = request::command_line(&tool_call, requests)
            .or_else(|| request::url(&tool_call, requests))
            .or_else(|| request.tool_call.fields.title.clone())
            .unwrap_or_else(|| A_TOOL.to_string());
        Some(Refusal {
            what: cut(
                &tako_redact::redact(&what, &daemon.secret_values()),
                LONGEST_REFUSAL,
            ),
            allowed_by,
        })
    }

    fn trusted_repo_folder(&self, daemon: &Daemon) -> Option<PathBuf> {
        let file = daemon.session_file(&self.session).ok()?;
        let folder = file.folder_of(&self.repo)?.to_path_buf();
        daemon.trust().is_trusted(&folder).then_some(folder)
    }

    pub fn deny_delivery(&self, daemon: &Daemon, temp: &Path) -> Delivery {
        let Some(deny) = &self.deny else {
            return Delivery::default();
        };
        let rules = self.rules(daemon);
        let denied = Denied {
            rules: rules.deny_rules(),
            types: rules.denied_types(),
        };
        deny::deliver(deny, &denied, &self.bases(daemon), temp)
    }

    pub fn deny_warning(&self, daemon: &Daemon, mode: Option<PermissionMode>) -> Option<String> {
        let rules = self.rules(daemon);
        deny::warning(
            &self.shown_name,
            mode,
            self.deny.as_ref(),
            rules.deny_rules(),
        )
    }

    fn rules(&self, daemon: &Daemon) -> Arc<RuleSet> {
        let folders = daemon.session_folders(&self.session).unwrap_or_default();
        let own = Own::of(self.limits.as_ref(), self.bot.as_ref());
        self.cache
            .rules_for_arm(daemon, &folders, self.bases(daemon), own)
    }

    fn bases(&self, daemon: &Daemon) -> PathBases {
        let folders = daemon.session_folders(&self.session).unwrap_or_default();
        let roots: Vec<PathBuf> = std::iter::once(self.worktree.clone())
            .chain(folders)
            .collect();
        load::bases(daemon, &roots)
    }
}

fn is_refused(request: &RequestPermissionRequest, decision: &Decision) -> bool {
    let Decision::Answer(answer) = decision else {
        return true;
    };
    let picked = request
        .options
        .iter()
        .find(|option| option.option_id == *answer);
    picked.is_some_and(|option| {
        matches!(
            option.kind,
            PermissionOptionKind::RejectOnce | PermissionOptionKind::RejectAlways
        )
    })
}
