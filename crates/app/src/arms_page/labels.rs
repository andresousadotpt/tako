use std::path::Path;

use tako_protocol::CallError;
use tako_protocol::agent::{Agent, AgentState, model_name, shown_name};
use tako_protocol::arm_file::{ArmOffPlace, ArmTool};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::model::{ModelSetting, ModelSource};
use tako_protocol::storage::FileError;
use tako_protocol::task::Intent;
use tako_terminal::visible;

use super::arm_rows::{ReadArm, Replaces};
use crate::labels::all_of;
use crate::labels::task::capitalized;
use crate::session_view::agent_for_new_arm;

pub const TITLE: &str = "Arms and loops";
pub const ARMS: &str = "Arms";
pub const LOOPS: &str = "Loops";
pub const SHOW: &str = "Show";
pub const GLOBAL_ONLY: &str = "Global only";
pub const ALL_REPOS_GROUPED: &str = "All repos, grouped";
pub const GLOBAL: &str = "Global";
pub const SEARCH_ARMS: &str = "Search arms";
pub const FOR_THIS_SESSION: &str = "For this session";
pub const EVERYWHERE: &str = "Everywhere";
pub const YOU: &str = "You";
pub const NONE: &str = "–";
pub const PLUS_NEW_ARM: &str = "+ New arm";
pub const YOUR_DEFAULT_LOOP: &str = "Your default loop:";
pub const AUTO: &str = "Auto";
pub const PLUS_NEW_LOOP: &str = "+ New loop";
pub const NEW_ARM: &str = "New arm";
pub const NEW_LOOP: &str = "New loop";
pub const NAME: &str = "Name";
pub const SHARED_WITH_YOUR_TEAM: &str = "Shared with your team, committed";
pub const STARTS_WITH_AN_EXAMPLE: &str = "It starts with a short example that only reads.";
pub const COPY_THE_STAGES_OF: &str = "Copy the stages of";
pub const CANCEL: &str = "Cancel";
pub const CREATE_AND_OPEN: &str = "Create and open file";
pub const COPY: &str = "Copy";
pub const EDIT: &str = "Edit";
pub const OWN_ARMS_ARE_LEFT_OUT: &str = "Its own arms and loops aren't in this list.";
pub const OFF_UNTIL_YOU_TRUST_IT: &str = "Off until you trust its config";
pub const OPEN_FILE: &str = "Open file";
pub const ARM_COLUMNS: [&str; 6] = ["ARM", "AGENT", "MODEL · EFFORT", "TOOLS", "STAGE", "ON"];
pub const LOOP_COLUMNS: [&str; 4] = ["LOOP", "STAGES", "AUTO PICKS IT FOR", "MODEL"];

const FROM_YOU: &str = "from you";
const SET_BY_THE_AGENT: &str = "set by the agent";

pub fn what_you_see(kind: &str, place: Option<&str>, is_grouped: bool) -> String {
    match place {
        _ if is_grouped => {
            format!("{kind} in every repo: the defaults, yours (global), and each repo's own.")
        }
        Some(repo) => {
            format!("{kind} that run in {repo}: the defaults, the repo's own, and yours (global).")
        }
        None => format!("{kind} that run in every repo: the defaults and yours (global)."),
    }
}

pub fn cant_save_your_default(why: &str) -> String {
    format!("tako couldn't save your default loop: {why}")
}

pub fn config_is_off(repo_name: &str) -> String {
    format!("The config in {repo_name} is off until you trust it.")
}

pub fn this_repo(name: &str) -> String {
    format!("This repo: {name}")
}

pub fn repo(name: &str) -> String {
    format!("{name} repo")
}

pub fn place(place: &DefinitionPlace, folder: &str, repo_name: &str) -> String {
    match place {
        DefinitionPlace::Shipped => "Default".to_string(),
        DefinitionPlace::Yours { .. } => format!("Yours · ~/.tako/{folder}"),
        DefinitionPlace::Repo { .. } => repo(repo_name),
    }
}

pub fn under_an_arm(place: &DefinitionPlace, read: &ReadArm, repo_name: &str) -> String {
    let what = match (off(&read.off, repo_name), &read.replaces, &read.replaced_by) {
        (Some(off), _, _) => Some(off),
        (None, Some(replaces), _) => Some(what_it_replaces(replaces)),
        (None, None, Some(by)) => Some(format!("replaced here by {}", visible(by))),
        (None, None, None) => None,
    };
    let from = match (place, &what) {
        (DefinitionPlace::Yours { .. }, Some(_)) => "Yours".to_string(),
        _ => self::place(place, "arms", repo_name),
    };
    match what {
        Some(what) => format!("{from} · {what}"),
        None => from,
    }
}

fn what_it_replaces(replaces: &Replaces) -> String {
    let arm = visible(&replaces.arm);
    if replaces.does {
        format!("replaces {arm} there")
    } else {
        format!("replaces {arm}")
    }
}

fn off(places: &[ArmOffPlace], repo_name: &str) -> Option<String> {
    let is_everywhere = places.contains(&ArmOffPlace::You);
    let in_the_repo = |place: &ArmOffPlace| matches!(place, ArmOffPlace::Repo { .. });
    match places {
        [] => None,
        _ if is_everywhere => Some("off everywhere".to_string()),
        places if places.iter().any(in_the_repo) => Some(format!("off in {repo_name}")),
        _ => Some("off for this session".to_string()),
    }
}

pub fn others_replace_it_too(replaces: &Replaces) -> Option<String> {
    let others: Vec<String> = replaces.others.iter().map(|name| visible(name)).collect();
    let verb = match others.as_slice() {
        [] => return None,
        [_] => "replaces",
        _ => "replace",
    };
    Some(format!(
        "{} {verb} it too. The {} runs until you turn one off.",
        all_of(&others),
        visible(&replaces.arm)
    ))
}

pub fn tools(tools: &[ArmTool]) -> String {
    let words: Vec<&str> = tools
        .iter()
        .map(|tool| match tool {
            ArmTool::Read => "read",
            ArmTool::Edit => "edit",
            ArmTool::Run => "run",
            ArmTool::Fetch => "fetch",
            ArmTool::Mcp => "mcp",
        })
        .collect();
    words.join(", ")
}

pub fn stages(stages: &[String]) -> String {
    if stages.is_empty() {
        return NONE.to_string();
    }
    let names: Vec<String> = stages.iter().map(|name| stage(name)).collect();
    names.join(", ")
}

pub fn stage(name: &str) -> String {
    capitalized(&visible(name))
}

pub fn auto_picks_it_for(intent: Option<Intent>) -> &'static str {
    match intent {
        Some(Intent::Feature) => "Building something new",
        Some(Intent::Debug) => "An error or a bug",
        Some(Intent::Refactor) => "An area you know well",
        Some(Intent::Urgent) => "A hotfix",
        Some(Intent::Research) => "A question",
        Some(Intent::Explore) => "A new codebase",
        Some(Intent::Learning) | None => NONE,
    }
}

pub fn turn_off(arm: &str) -> String {
    format!("Turn {} off", visible(arm))
}

pub fn in_repo(name: &str) -> String {
    format!("In {name}")
}

pub fn cant_turn(reason: &str) -> String {
    format!("tako couldn't change this: {reason}")
}

pub fn yours_in(folder: &str) -> String {
    format!("Yours, in ~/.tako/{folder}")
}

pub fn in_a_repo(name: &str) -> String {
    format!("Repo: {name}")
}

pub fn picked(name: &str) -> String {
    format!("✓ {name}")
}

pub fn starts_as(arm: &str) -> String {
    format!("It starts as a copy of {}.", visible(arm))
}

pub fn cant_create(error: &CallError) -> String {
    match error {
        CallError::Rpc(error) => visible(&error.message),
        other => format!("tako couldn't create the file: {other}."),
    }
}

pub fn cant_edit(error: &CallError) -> String {
    format!(
        "tako couldn't copy the file: {}",
        visible(&error.to_string())
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Limit {
    ReadOnlyMode(String),
    RunsCommands(String),
}

pub fn limit(tools: &[ArmTool], agent: &Agent) -> Option<Limit> {
    let name = visible(&agent.shown_name);
    let hides = |tool| agent.hides_tools.contains(&tool);
    let cant_edit = !tools.contains(&ArmTool::Edit);
    if agent.state == AgentState::Broken {
        None
    } else if cant_edit {
        (!hides(ArmTool::Edit)).then(|| {
            Limit::ReadOnlyMode(format!(
                "Runs in Read only mode, because {name} has no other limit."
            ))
        })
    } else if tools.contains(&ArmTool::Run) || hides(ArmTool::Run) || !agent.has_sandbox {
        None
    } else {
        Some(Limit::RunsCommands(format!(
            "{name} can still run commands in its sandbox without asking."
        )))
    }
}

pub fn cant_list(reason: &str) -> String {
    format!("tako can't list your arms and loops: {reason}")
}

pub fn no_arm_matches(query: &str) -> String {
    format!("No arm matches \"{query}\".")
}

pub fn why_it_fails(error: &FileError) -> String {
    let reason = visible(&error.message);
    match error.line {
        Some(line) => format!("Line {line}: {reason}"),
        None => reason,
    }
}

pub fn cant_use(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("tako can't use {}", visible(&name))
}

pub struct ShownModel {
    pub agent_id: Option<String>,
    pub agent: String,
    pub model: String,
    pub source: String,
}

pub fn shown_model(
    own: Option<(&ModelSetting, ModelSource)>,
    yours: Option<&ModelSetting>,
    agents: &[Agent],
) -> ShownModel {
    let used = own.or_else(|| yours.map(|model| (model, ModelSource::You)));
    let setting = used.map(|(model, _)| model);
    let agent = agent_for_new_arm(setting, yours, agents);
    let agent_name = agent
        .as_deref()
        .map(|agent| visible(shown_name(agents, agent)));
    let model = match (setting.and_then(|model| model.name.as_deref()), &agent_name) {
        (Some(id), _) => visible(model_name(agents, agent.as_deref().unwrap_or_default(), id)),
        (None, Some(agent)) => format!("{agent} default"),
        (None, None) => crate::labels::AGENTS_DEFAULT_MODEL.to_string(),
    };
    let effort = setting
        .and_then(|model| model.effort.as_deref())
        .map(visible);
    ShownModel {
        agent_id: agent,
        agent: agent_name.unwrap_or_else(|| NONE.to_string()),
        model: [Some(model), effort]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · "),
        source: match used {
            Some((_, ModelSource::You)) => FROM_YOU.to_string(),
            Some((_, source)) => format!("from {}", source.name()),
            None => SET_BY_THE_AGENT.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;
    use tako_protocol::types::SessionId;

    use super::*;

    fn read(off: Vec<ArmOffPlace>, replaces: Option<Replaces>, by: Option<&str>) -> ReadArm {
        let fields = json!({
            "shown_name": null, "tools": ["read"], "model": null, "replaces": null,
            "stage": null, "changes": [], "writes_plan": false,
        });
        ReadArm {
            fields: serde_json::from_value(fields).unwrap(),
            stages: Vec::new(),
            off,
            replaces,
            replaced_by: by.map(str::to_string),
        }
    }

    fn replaces(does: bool, others: &[&str]) -> Replaces {
        Replaces {
            arm: "Reviewer".to_string(),
            does,
            others: others.iter().map(|name| name.to_string()).collect(),
        }
    }

    #[test]
    fn the_line_under_an_arm_says_where_it_is_from_and_what_it_does_there() {
        let yours = DefinitionPlace::Yours {
            path: PathBuf::from("/Users/example/.tako/arms/a.yaml"),
        };
        let repo = DefinitionPlace::Repo {
            folder: PathBuf::from("/Users/example/repos/api"),
            path: PathBuf::from("/Users/example/repos/api/.tako/arms/a.yaml"),
        };
        let says = |place: &DefinitionPlace, read: ReadArm| under_an_arm(place, &read, "api");
        assert_eq!(
            says(&yours, read(Vec::new(), None, None)),
            "Yours · ~/.tako/arms"
        );
        let replacing = read(Vec::new(), Some(replaces(true, &[])), None);
        assert_eq!(says(&repo, replacing), "api repo · replaces Reviewer there");
        let replaced = read(Vec::new(), None, Some("rust-reviewer"));
        assert_eq!(
            says(&DefinitionPlace::Shipped, replaced),
            "Default · replaced here by rust-reviewer"
        );
    }

    #[test]
    fn an_arm_that_is_off_says_the_widest_place() {
        let session = ArmOffPlace::Session {
            session: SessionId("s1".to_string()),
        };
        let repo = ArmOffPlace::Repo {
            folder: PathBuf::from("/Users/example/repos/api"),
        };
        assert_eq!(off(&[], "api"), None);
        assert_eq!(
            off(std::slice::from_ref(&session), "api").as_deref(),
            Some("off for this session")
        );
        let both = [session.clone(), repo.clone()];
        assert_eq!(off(&both, "api").as_deref(), Some("off in api"));
        let all = [session, repo, ArmOffPlace::You];
        assert_eq!(off(&all, "api").as_deref(), Some("off everywhere"));
    }

    #[test]
    fn arms_that_replace_the_same_one_are_named() {
        assert_eq!(others_replace_it_too(&replaces(true, &[])), None);
        assert_eq!(
            others_replace_it_too(&replaces(false, &["ui-reviewer"])).as_deref(),
            Some("ui-reviewer replaces it too. The Reviewer runs until you turn one off.")
        );
        let two = others_replace_it_too(&replaces(false, &["a", "b"])).unwrap();
        assert!(two.contains(" replace it too."), "{two}");
    }

    #[test]
    fn a_model_says_where_it_comes_from() {
        let setting = |value| serde_json::from_value::<ModelSetting>(value).unwrap();
        let own = setting(json!({"agent": "codex", "effort": "high"}));
        let yours = setting(json!({"agent": "claude-code", "name": "sonnet"}));
        let from_the_arm = shown_model(Some((&own, ModelSource::Arm)), Some(&yours), &[]);
        assert_eq!(from_the_arm.model, "codex default · high");
        assert_eq!(from_the_arm.source, "from the arm");
        let from_you = shown_model(None, Some(&yours), &[]);
        assert_eq!(
            (from_you.model.as_str(), from_you.source.as_str()),
            ("sonnet", "from you")
        );
        let unset = shown_model(None, None, &[]);
        assert_eq!(
            (unset.agent.as_str(), unset.source.as_str()),
            (NONE, SET_BY_THE_AGENT)
        );
    }

    #[test]
    fn a_limit_shows_only_when_the_agent_cant_do_better() {
        let agent = |hides: serde_json::Value, state: &str| -> Agent {
            serde_json::from_value(json!({
                "name": "codex", "shown_name": "Codex", "source": "shipped", "state": state,
                "reason": null, "version": null, "modes": [], "models": [],
                "grayed_out_models": [], "efforts": [], "attach": null,
                "hides_tools": hides, "has_sandbox": true,
            }))
            .unwrap()
        };
        let codex = agent(json!([]), "ready");
        let claude = agent(json!(["edit", "run"]), "ready");
        assert!(matches!(
            limit(&[ArmTool::Read], &codex),
            Some(Limit::ReadOnlyMode(_))
        ));
        assert!(matches!(
            limit(&[ArmTool::Read, ArmTool::Edit], &codex),
            Some(Limit::RunsCommands(_))
        ));
        assert_eq!(limit(&[ArmTool::Edit, ArmTool::Run], &codex), None);
        assert_eq!(limit(&[ArmTool::Read], &claude), None);
        assert_eq!(limit(&[ArmTool::Edit], &claude), None);
        let broken = agent(json!([]), "broken");
        assert_eq!(limit(&[ArmTool::Read], &broken), None);
    }

    #[test]
    fn names_from_a_repo_show_their_hidden_characters() {
        assert_ne!(stage("re\u{202e}ad"), "Re\u{202e}ad");
        assert_ne!(turn_off("a\u{200b}b"), "Turn a\u{200b}b off");
    }
}
