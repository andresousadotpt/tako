use std::fs;
use std::path::Path;
use std::sync::Arc;

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, script_path, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::arm::{ArmFailed, ArmStartParams, ArmTurnEnded};
use tako_protocol::model::{
    ArmModel, ModelEfforts, ModelNotOfferedData, ModelSetting, ModelSource,
};
use tako_protocol::session::SessionInfo;
use tako_protocol::{code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const PROFILE_MODELS: &str = "models: [big, small]\n";

struct Running {
    arms: Arms,
    _repo: tempfile::TempDir,
}

impl std::ops::Deref for Running {
    type Target = Arms;

    fn deref(&self) -> &Arms {
        &self.arms
    }
}

fn options(model: &str, effort: &str) -> String {
    format!(
        "configOptions: [{{ id: model, name: Model, category: model, type: select, currentValue: {model}, options: [{{ value: big, name: Big }}, {{ value: small, name: Small }}] }}, {{ id: effort, name: Effort, category: thought_level, type: select, currentValue: {effort}, options: [{{ value: medium, name: Medium }}, {{ value: low, name: Low }}] }}]"
    )
}

fn handshake() -> String {
    format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          reply: {{ {} }}\n",
        options("big", "medium")
    )
}

fn sets(option: &str, value: &str, model: &str, effort: &str) -> String {
    format!(
        "    - expect:\n          method: session/set_config_option\n          params: {{ configId: {option}, value: {value} }}\n          reply: {{ {} }}\n",
        options(model, effort)
    )
}

const ONE_TURN: &str = "    - expect: session/prompt\n    - end_turn\n";

fn runs_on(model: &str) -> String {
    format!(
        "{}{}{ONE_TURN}",
        handshake(),
        sets("model", model, model, "medium")
    )
}

fn named(name: &str) -> Option<ModelSetting> {
    Some(ModelSetting {
        agent: None,
        name: Some(name.to_string()),
        effort: None,
    })
}

fn agent<'a>(name: &'a str, script: &'a str) -> FakeAgent<'a> {
    FakeAgent {
        name,
        script,
        extra: PROFILE_MODELS,
    }
}

fn start(agents: &[FakeAgent], settings: &str, session: Option<ModelSetting>) -> Running {
    let home = TempHome::new();
    fs::write(home.path().join("settings.yaml"), settings).unwrap();
    write_agents(home.path(), Path::new(FAKE_AGENT), agents);
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    Running {
        arms: Arms::open_with_model(takod, &[repo.path()], session),
        _repo: repo,
    }
}

fn start_arm(arms: &Arms, agent: &str, model: Option<ModelSetting>) -> tako_protocol::arm::ArmId {
    let params = ArmStartParams {
        model,
        ..arms.params(None, agent, "Hi")
    };
    arms.app.start_arm(&params).expect("arm.start failed").arm
}

#[test]
fn an_arm_runs_on_its_own_model_and_another_on_the_sessions() {
    let own = runs_on("small");
    let session = runs_on("big");
    let arms = start(
        &[agent("fake", &own), agent("tester", &session)],
        "",
        named("big"),
    );
    let writer = start_arm(&arms, "fake", named("small"));
    let tester = start_arm(&arms, "tester", None);
    let models: Vec<ArmModel> = arms.each_of(method::ARM_MODEL, &[&writer, &tester]);
    let runs: Vec<(Option<&str>, Option<ModelSource>)> = models
        .iter()
        .map(|model| (model.model.as_deref(), model.from))
        .collect();
    assert_eq!(
        runs,
        [
            (Some("small"), Some(ModelSource::Arm)),
            (Some("big"), Some(ModelSource::Session))
        ]
    );
}

#[test]
fn an_arm_in_a_loop_runs_on_its_own_model_or_else_on_its_stages() {
    let (small, big) = (runs_on("small"), runs_on("big"));
    let arms = start(
        &[agent("fake", &small), agent("tester", &big)],
        "",
        named("big"),
    );
    let home = arms.takod.home();
    for (file, text) in [
        (
            "arms/plain.yaml",
            "name: plain\ntools: [read]\nprompt: Look.\n",
        ),
        (
            "arms/own.yaml",
            "name: own\ntools: [read]\nmodel: { agent: tester, name: big }\nprompt: Look.\n",
        ),
        (
            "loops/look.yaml",
            "name: look\nmodel: { agent: tester, name: big }\nstages:\n    - stage: read\n      model: { agent: fake, name: small }\n      arms: [plain, own]\n",
        ),
    ] {
        let path = home.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    arms.start("fake", "/look Read the client.");

    let next = || -> ArmModel {
        params(&arms.next_where(|notification| notification.method == method::ARM_MODEL))
    };
    let mut runs = [next(), next()].map(|model| (model.model, model.from));
    runs.sort_by(|one, other| one.0.cmp(&other.0));
    assert_eq!(
        runs,
        [
            (Some("big".to_string()), Some(ModelSource::Arm)),
            (Some("small".to_string()), Some(ModelSource::LoopStage))
        ]
    );
}

fn wait_for_the_sessions_model(arms: &Arms, name: &str) {
    let model = named(name);
    arms.next_where(|notification| {
        notification.method == method::SESSION_CHANGED
            && params::<SessionInfo>(notification).model == model
    });
}

fn model_of(info: &SessionInfo, arm: &tako_protocol::arm::ArmId) -> Option<String> {
    info.arms
        .iter()
        .find(|live| live.arm == *arm)
        .and_then(|live| live.model.as_ref())
        .and_then(|model| model.model.clone())
}

#[test]
fn a_new_session_model_reaches_only_the_arms_that_start_after_it() {
    let first = format!(
        "{}{}    - expect: session/prompt\n    - wait_for_cancel\n",
        handshake(),
        sets("model", "small", "small", "medium")
    );
    let second = runs_on("big");
    let arms = start(&[agent("fake", &first), agent("tester", &second)], "", None);
    arms.app
        .set_session_model(&arms.session, named("small"))
        .unwrap();
    wait_for_the_sessions_model(&arms, "small");
    let writer = start_arm(&arms, "fake", None);
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &writer);
    assert_eq!(
        (model.model.as_deref(), model.from),
        (Some("small"), Some(ModelSource::Session))
    );
    arms.app
        .set_session_model(&arms.session, named("big"))
        .unwrap();
    let tester = start_arm(&arms, "tester", None);
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &tester);
    assert_eq!(
        (model.model.as_deref(), model.from),
        (Some("big"), Some(ModelSource::Session))
    );
    let info = arms.app.get_session(&arms.session).unwrap();
    assert_eq!(info.model, named("big"));
    assert_eq!(model_of(&info, &writer).as_deref(), Some("small"));
    assert_eq!(model_of(&info, &tester).as_deref(), Some("big"));
}

#[test]
fn an_unknown_model_fails_the_arm_with_its_name() {
    let script = handshake();
    let arms = start(&[agent("fake", &script)], "", None);
    let arm = start_arm(&arms, "fake", named("huge"));
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.code, code::MODEL_NOT_OFFERED);
    assert!(failed.message.contains("`huge`"), "{}", failed.message);
}

#[test]
fn a_model_the_agent_lists_but_the_profile_doesnt_fails_the_arm() {
    let script = handshake();
    let only_big = FakeAgent {
        name: "fake",
        script: &script,
        extra: "models: [big]\n",
    };
    let arms = start(&[only_big], "", None);
    let arm = start_arm(&arms, "fake", named("small"));
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.code, code::MODEL_NOT_OFFERED);
    assert!(failed.message.contains("`small`"), "{}", failed.message);
}

#[test]
fn an_effort_the_agent_doesnt_offer_falls_back_and_says_so() {
    let script = format!(
        "{}{}{ONE_TURN}",
        handshake(),
        sets("model", "small", "small", "medium")
    );
    let arms = start(&[agent("fake", &script)], "", None);
    let wanted = Some(ModelSetting {
        agent: None,
        name: Some("small".to_string()),
        effort: Some("max".to_string()),
    });
    let arm = start_arm(&arms, "fake", wanted);
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    assert_eq!(model.effort.as_deref(), Some("medium"));
    let reason = model.reason.unwrap_or_default();
    assert!(reason.contains("`max`"), "{reason}");
}

#[test]
fn sets_the_effort_and_reads_it_back() {
    let script = format!(
        "{}{}{}{ONE_TURN}",
        handshake(),
        sets("model", "small", "small", "medium"),
        sets("effort", "low", "small", "low")
    );
    let arms = start(&[agent("fake", &script)], "", None);
    let wanted = Some(ModelSetting {
        agent: None,
        name: Some("small".to_string()),
        effort: Some("low".to_string()),
    });
    let arm = start_arm(&arms, "fake", wanted);
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    assert_eq!(
        (
            model.model.as_deref(),
            model.effort.as_deref(),
            model.reason
        ),
        (Some("small"), Some("low"), None)
    );
}

#[test]
fn an_arm_with_no_other_level_runs_on_your_default() {
    let script = runs_on("small");
    let arms = start(&[agent("fake", &script)], "model:\n    name: small\n", None);
    let arm = start_arm(&arms, "fake", None);
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    assert_eq!(model.from, Some(ModelSource::You));
}

#[test]
fn an_arm_with_no_model_anywhere_runs_on_the_agents_own() {
    let script = format!("{}{ONE_TURN}", handshake());
    let arms = start(&[agent("fake", &script)], "", None);
    let arm = start_arm(&arms, "fake", None);
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    assert_eq!(
        (model.model.as_deref(), model.effort.as_deref(), model.from),
        (Some("big"), Some("medium"), None)
    );
}

#[test]
fn a_setting_for_another_agent_is_refused() {
    let script = handshake();
    let arms = start(
        &[agent("fake", &script)],
        "model:\n    agent: codex\n",
        None,
    );
    let error = rpc_error(arms.app.start_arm(&arms.params(None, "fake", "Hi")));
    assert_eq!(error.code, code::MODEL_NOT_OFFERED);
    let data: ModelNotOfferedData = error.data_as().unwrap();
    assert_eq!(
        (data.agent.as_str(), data.from),
        ("codex", ModelSource::You)
    );
}

#[test]
fn the_agent_list_grays_out_models_the_last_agent_session_didnt_list() {
    let script = runs_on("small");
    let three = FakeAgent {
        name: "fake",
        script: &script,
        extra: "models: [big, small, huge]\n",
    };
    let arms = start(&[three], "", None);
    let before = arms.app.list_agents().unwrap().agents;
    assert_eq!(before[0].models, ["big", "small", "huge"]);
    assert!(before[0].grayed_out_models.is_empty());
    let arm = start_arm(&arms, "fake", named("small"));
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    assert_eq!(model.grayed_out[0].model, "huge");
    let after = arms.app.list_agents().unwrap().agents;
    assert_eq!(after[0].models, ["big", "small"]);
    assert_eq!(after[0].grayed_out_models[0].model, "huge");
}

#[test]
fn the_agent_list_carries_the_model_names_the_agent_reported() {
    let script = runs_on("small");
    let arms = start(&[agent("fake", &script)], "", None);
    assert!(
        arms.app.list_agents().unwrap().agents[0]
            .model_names
            .is_empty()
    );
    let arm = start_arm(&arms, "fake", named("small"));
    let _: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    let after = arms.app.list_agents().unwrap().agents;
    assert_eq!(after[0].model_names["big"], "Big");
    assert_eq!(after[0].model_names["small"], "Small");
}

fn older_list(model: &str) -> String {
    format!(
        "models: {{ currentModelId: {model}, availableModels: [{{ modelId: auto, name: Auto }}, {{ modelId: flash, name: Flash }}] }}"
    )
}

#[test]
fn an_arm_runs_on_a_model_from_the_older_list() {
    let script = format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          reply: {{ {} }}\n    - expect:\n          method: session/set_model\n          params: {{ modelId: flash }}\n{ONE_TURN}",
        older_list("auto")
    );
    let older = FakeAgent {
        name: "fake",
        script: &script,
        extra: "",
    };
    let arms = start(&[older], "", None);
    let arm = start_arm(&arms, "fake", named("flash"));
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    assert_eq!(
        (model.model.as_deref(), model.reason),
        (Some("flash"), None)
    );
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let after = arms.app.list_agents().unwrap().agents;
    assert_eq!(after[0].models, ["auto", "flash"]);
    assert_eq!(after[0].model_names["flash"], "Flash");
}

fn options_with_efforts(model: &str, efforts: &[&str]) -> String {
    let choices: Vec<String> = efforts
        .iter()
        .map(|effort| format!("{{ value: {effort}, name: {effort} }}"))
        .collect();
    format!(
        "configOptions: [{{ id: model, name: Model, category: model, type: select, currentValue: {model}, options: [{{ value: big, name: Big }}, {{ value: small, name: Small }}] }}, {{ id: effort, name: Effort, category: thought_level, type: select, currentValue: {}, options: [{}] }}]",
        efforts[0],
        choices.join(", ")
    )
}

fn listed(model: &str, efforts: &[&str]) -> ModelEfforts {
    ModelEfforts {
        model: model.to_string(),
        efforts: efforts.iter().map(|effort| effort.to_string()).collect(),
    }
}

#[test]
fn the_agent_list_carries_the_efforts_each_model_listed() {
    let script = format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          reply: {{ {} }}\n    - expect:\n          method: session/set_config_option\n          params: {{ configId: model, value: small }}\n          reply: {{ {} }}\n{ONE_TURN}",
        options_with_efforts("big", &["medium", "low"]),
        options_with_efforts("small", &["high", "max"])
    );
    let arms = start(&[agent("fake", &script)], "", None);
    let before = arms.app.list_agents().unwrap().agents;
    assert!(before[0].efforts.is_empty());
    let arm = start_arm(&arms, "fake", named("small"));
    let _: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    let after = arms.app.list_agents().unwrap().agents;
    assert_eq!(
        after[0].efforts,
        [
            listed("big", &["medium", "low"]),
            listed("small", &["high", "max"])
        ]
    );
}

#[test]
fn the_agent_list_carries_the_profiles_efforts_until_the_agent_lists_its_own() {
    let script = format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          reply: {{ {} }}\n{ONE_TURN}",
        options_with_efforts("big", &["medium", "low"])
    );
    let profiled = FakeAgent {
        name: "fake",
        script: &script,
        extra: "models: [big, small]\nefforts:\n    big: [low, high]\n    small: [low]\n",
    };
    let arms = start(&[profiled], "", None);
    let before = arms.app.list_agents().unwrap().agents;
    assert_eq!(
        before[0].efforts,
        [listed("big", &["low", "high"]), listed("small", &["low"])]
    );
    let arm = start_arm(&arms, "fake", None);
    let _: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    let after = arms.app.list_agents().unwrap().agents;
    assert_eq!(
        after[0].efforts,
        [listed("big", &["medium", "low"]), listed("small", &["low"])]
    );
}

#[test]
fn a_restored_arm_sets_its_model_again() {
    let home = Arc::new(TempHome::new());
    let repo = repo_with_readme("# api\n");
    let load = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n";
    let first = format!(
        "{load}    - expect:\n          method: session/new\n          reply: {{ {} }}\n{}{ONE_TURN}",
        options("big", "medium"),
        sets("model", "small", "small", "medium")
    );
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent("fake", &first)]);
    let takod = TestTakod::start_shared(Arc::clone(&home), |config| {
        config.shipped_agents = Vec::new()
    });
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = start_arm(&arms, "fake", named("small"));
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    drop(arms);
    let restored = format!(
        "{load}    - expect:\n          method: session/load\n          reply: {{ {} }}\n{}",
        options("big", "medium"),
        sets("model", "small", "small", "medium")
    );
    fs::write(script_path(home.path(), "fake"), restored).unwrap();
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let arms = Arms::open(takod, &[repo.path()]);
    arms.app.arm_history(&arm).unwrap();
    let model: ArmModel = arms.next_of(method::ARM_MODEL, &arm);
    assert_eq!(
        (model.model.as_deref(), model.from),
        (Some("small"), Some(ModelSource::Arm))
    );
}
