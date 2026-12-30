pub mod acp_registry;
pub mod adapter;
pub mod catalog;
pub mod delivery;
pub mod deny;
pub mod download;
pub mod env;
pub mod installed;
pub mod installer;
pub mod load;
pub mod manifest;
pub mod node;
pub mod npm_package;
pub mod own_agent;
pub mod path_forms;
pub mod profile;
pub mod requests;
pub mod run;
pub mod shipped;
pub mod start;
pub mod status;
pub mod version;
pub mod your_path;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value};
use tako_protocol::agent::{Agent, AgentState};
use tako_protocol::model::ModelEfforts;
use tokio::sync::Notify;

use self::catalog::Catalog;
use self::env::{AgentEnv, AgentEnvSetup};
use self::load::{Loaded, Profiles};
use self::manifest::HashCache;
use self::profile::{Attach, Delivery, Modes, Profile, Start};
use self::run::StopSwitch;
use self::shipped::ShippedProfile;
use self::start::{Named, NotReady, StartPlan};
use self::status::Activity;
use self::your_path::{Read, YourPath};
use crate::model_settings::offer::{self, ModelNames, Offer};
use crate::trust::files::AgentConfig;

#[derive(Debug, Default)]
struct Registry {
    profiles: Profiles,
    fetching: BTreeMap<String, StopSwitch>,
    problems: BTreeMap<String, NotReady>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub name: String,
    pub loaded: Loaded,
    pub activity: Activity,
    pub problem: Option<NotReady>,
}

#[derive(Debug)]
pub struct Agents {
    home: PathBuf,
    shipped: Vec<ShippedProfile>,
    catalog: Catalog,
    registry: Mutex<Registry>,
    fetch_ended: Notify,
    signed_out: Mutex<BTreeSet<String>>,
    hashes: Mutex<HashCache>,
    your_path: YourPath,
    versions: Mutex<BTreeMap<String, String>>,
    listed_models: Mutex<BTreeMap<String, Vec<String>>>,
    listed_efforts: Mutex<BTreeMap<String, BTreeMap<String, Vec<String>>>>,
    listed_names: Mutex<BTreeMap<String, ModelNames>>,
}

impl Agents {
    pub fn new(home: &Path, cache: &Path, shipped: Vec<ShippedProfile>) -> Agents {
        Agents {
            home: home.to_path_buf(),
            shipped,
            catalog: Catalog::new(cache),
            registry: Mutex::new(Registry::default()),
            fetch_ended: Notify::new(),
            signed_out: Mutex::new(BTreeSet::new()),
            hashes: Mutex::new(HashCache::default()),
            your_path: YourPath::default(),
            versions: Mutex::new(BTreeMap::new()),
            listed_models: Mutex::new(BTreeMap::new()),
            listed_efforts: Mutex::new(BTreeMap::new()),
            listed_names: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn shipped_names(&self) -> Vec<String> {
        load::shipped_names(&self.shipped)
    }

    pub fn reload(&self) -> Vec<String> {
        let profiles = load::load(&self.home, &self.shipped);
        let mut registry = self.registry();
        let changed: Vec<String> = changed_names(&registry.profiles, &profiles);
        for name in &changed {
            registry.problems.remove(name);
        }
        registry.profiles = profiles;
        changed
    }

    pub fn set_env(&self, env: AgentEnv) {
        self.your_path.set(env);
    }

    pub async fn env(&self) -> AgentEnv {
        self.your_path.get().await
    }

    pub async fn read_your_path(&self, setup: AgentEnvSetup) -> Read {
        self.your_path.read(setup).await
    }

    pub fn use_until_the_first_read(&self, env: AgentEnv) {
        self.your_path.use_until_the_first_read(env);
    }

    pub fn snapshots(&self) -> Vec<Snapshot> {
        let registry = self.registry();
        let shipped = self.shipped_names();
        let mut names: Vec<&String> = registry.profiles.keys().collect();
        names.sort_by_key(|name| {
            let place = shipped.iter().position(|shipped| shipped == *name);
            place.unwrap_or(shipped.len())
        });
        names
            .into_iter()
            .filter_map(|name| snapshot_of(&registry, name))
            .collect()
    }

    pub fn snapshot(&self, name: &str) -> Option<Snapshot> {
        snapshot_of(&self.registry(), name)
    }

    pub fn begin_fetch(&self, name: &str) -> Option<StopSwitch> {
        let mut registry = self.registry();
        if registry.fetching.contains_key(name) {
            return None;
        }
        registry.problems.remove(name);
        let switch = StopSwitch::default();
        registry.fetching.insert(name.to_string(), switch.clone());
        Some(switch)
    }

    pub fn stop_fetch(&self, name: &str) {
        if let Some(switch) = self.registry().fetching.get(name) {
            switch.stop();
        }
    }

    pub fn problem(&self, name: &str) -> Option<NotReady> {
        self.registry().problems.get(name).cloned()
    }

    pub fn forget_problem(&self, name: &str) {
        self.registry().problems.remove(name);
    }

    pub fn end_fetch(&self, name: &str, problem: Option<NotReady>) {
        let mut registry = self.registry();
        registry.fetching.remove(name);
        self::remember(&mut registry, name, problem);
        drop(registry);
        self.fetch_ended.notify_waiters();
    }

    pub fn note_signed_out(&self, name: &str) -> bool {
        self.signed_out().insert(name.to_string())
    }

    pub fn note_signed_in(&self, name: &str) -> bool {
        self.signed_out().remove(name)
    }

    fn signed_out(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.signed_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_fetching(&self, name: &str) -> bool {
        self.registry().fetching.contains_key(name)
    }

    pub async fn until_fetched(&self, name: &str) -> Result<(), NotReady> {
        loop {
            let ended = self.fetch_ended.notified();
            if !self.is_fetching(name) {
                break;
            }
            ended.await;
        }
        self.registry()
            .problems
            .get(name)
            .cloned()
            .map_or(Ok(()), Err)
    }

    pub fn start_plan(&self, name: &str, env: &AgentEnv) -> Result<StartPlan, NotReady> {
        let snapshot = self.snapshot(name).ok_or_else(|| NotReady {
            state: AgentState::NotInstalled,
            reason: format!("No agent profile has the name {name}."),
            details: None,
        })?;
        let definition = match snapshot.loaded {
            Loaded::Usable(definition) => definition,
            Loaded::Broken { reason, .. } => {
                return Err(NotReady {
                    state: AgentState::Broken,
                    reason,
                    details: None,
                });
            }
        };
        let mut hashes = self.hashes.lock().unwrap_or_else(PoisonError::into_inner);
        let start = &definition.profile.start;
        let agent = Named {
            name,
            shown_name: &definition.profile.shown_name,
        };
        let planned = start::plan(&self.home, agent, start, env, &mut hashes)
            .map(|plan| with_its_modes(plan, definition.profile.modes.as_ref()));
        drop(hashes);
        let problem = planned
            .as_ref()
            .err()
            .filter(|not_ready| not_ready.state == AgentState::Broken)
            .cloned();
        self::remember(&mut self.registry(), name, problem);
        planned
    }

    pub fn modes(&self, name: &str) -> Option<Modes> {
        match &self.registry().profiles.get(name)? {
            Loaded::Usable(definition) => definition.profile.modes.clone(),
            Loaded::Broken { .. } => None,
        }
    }

    pub fn models(&self, name: &str) -> Vec<String> {
        match self.registry().profiles.get(name) {
            Some(Loaded::Usable(definition)) => definition.profile.models.clone(),
            _ => Vec::new(),
        }
    }

    pub fn remember_models(&self, name: &str, listed: Option<Vec<String>>) -> bool {
        let Some(listed) = listed else {
            return false;
        };
        let mut remembered = self.listed_models();
        if remembered.get(name) == Some(&listed) {
            return false;
        }
        remembered.insert(name.to_string(), listed);
        true
    }

    pub fn remember_efforts(&self, name: &str, listed: &[ModelEfforts]) -> bool {
        let mut remembered = self.listed_efforts();
        let per_model = remembered.entry(name.to_string()).or_default();
        let mut changed = false;
        for model in listed {
            if per_model.get(&model.model) != Some(&model.efforts) {
                per_model.insert(model.model.clone(), model.efforts.clone());
                changed = true;
            }
        }
        changed
    }

    pub fn remember_model_names(&self, name: &str, listed: &ModelNames) -> bool {
        let mut remembered = self.listed_names();
        let known = remembered.entry(name.to_string()).or_default();
        let before = known.clone();
        known.extend(listed.clone());
        *known != before
    }

    pub fn model_names(&self, name: &str) -> ModelNames {
        self.listed_names().get(name).cloned().unwrap_or_default()
    }

    pub fn attach(&self, name: &str) -> Option<Attach> {
        match self.registry().profiles.get(name)? {
            Loaded::Usable(definition) => definition.profile.attach.clone(),
            Loaded::Broken { .. } => None,
        }
    }

    pub fn profile(&self, name: &str) -> Option<Profile> {
        match self.registry().profiles.get(name)? {
            Loaded::Usable(definition) => Some(definition.profile.clone()),
            Loaded::Broken { .. } => None,
        }
    }

    pub fn shown_name(&self, name: &str) -> String {
        match self.registry().profiles.get(name) {
            Some(Loaded::Usable(definition)) => definition.profile.shown_name.clone(),
            _ => name.to_string(),
        }
    }

    pub fn untrusted(&self, name: &str) -> Option<Delivery> {
        match self.registry().profiles.get(name)? {
            Loaded::Usable(definition) => definition.profile.untrusted.clone(),
            Loaded::Broken { .. } => None,
        }
    }

    pub fn without_mcp(&self, name: &str) -> Option<Delivery> {
        match self.registry().profiles.get(name)? {
            Loaded::Usable(definition) => definition.profile.without_mcp.clone(),
            Loaded::Broken { .. } => None,
        }
    }

    pub fn repo_config(&self) -> Vec<AgentConfig> {
        self.registry()
            .profiles
            .values()
            .filter_map(|loaded| match loaded {
                Loaded::Usable(definition) if !definition.profile.repo_config.is_empty() => {
                    Some(AgentConfig {
                        shown_name: definition.profile.shown_name.clone(),
                        paths: definition.profile.repo_config.clone(),
                    })
                }
                _ => None,
            })
            .collect()
    }

    pub fn search_tools_meta(&self, name: &str) -> Map<String, Value> {
        match self.registry().profiles.get(name) {
            Some(Loaded::Usable(definition)) => definition.profile.search_tools_meta.clone(),
            _ => Map::new(),
        }
    }

    pub fn describe(&self, snapshot: &Snapshot, env: &AgentEnv) -> Agent {
        let mut agent = status::describe(
            &self.home,
            &snapshot.name,
            &snapshot.loaded,
            env,
            snapshot.activity,
            snapshot.problem.as_ref(),
        );
        let offer = self.offer(&snapshot.name, &snapshot.loaded);
        agent.models = offer.models;
        agent.grayed_out_models = offer.grayed_out;
        agent.model_names = self.model_names(&snapshot.name);
        agent.efforts = self.efforts(&snapshot.name, &snapshot.loaded);
        agent.update = self.update_of(&snapshot.loaded);
        agent.is_signed_out = self.signed_out().contains(&snapshot.name);
        self.remember_version(&agent, &snapshot.loaded);
        agent
    }

    fn update_of(&self, loaded: &Loaded) -> Option<String> {
        let Loaded::Usable(definition) = loaded else {
            return None;
        };
        let Start::Installed(installed) = &definition.profile.start else {
            return None;
        };
        let last = self.catalog.last_read();
        let listed = last.find(&installed.name)?;
        let is_an_update = listed.get.is_something() && listed.is_newer_than(installed);
        is_an_update.then(|| listed.version.clone())
    }

    pub fn last_version(&self, name: &str) -> Option<String> {
        self.versions().get(name).cloned()
    }

    fn remember_version(&self, agent: &Agent, loaded: &Loaded) {
        let version = match loaded {
            Loaded::Usable(definition) => match &definition.profile.start {
                Start::Npm(npm) if agent.version.as_ref() == Some(&npm.version) => {
                    Some(format!("adapter {}", npm.version))
                }
                Start::Npm(_) => agent.version.clone(),
                Start::Command(_) | Start::Installed(_) => agent.version.clone(),
            },
            Loaded::Broken { .. } => None,
        };
        let mut versions = self.versions();
        match version {
            Some(version) => versions.insert(agent.name.clone(), version),
            None => versions.remove(&agent.name),
        };
    }

    fn versions(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        self.versions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn efforts(&self, name: &str, loaded: &Loaded) -> Vec<ModelEfforts> {
        let Loaded::Usable(definition) = loaded else {
            return Vec::new();
        };
        let mut per_model = definition.profile.efforts.clone();
        if let Some(listed) = self.listed_efforts().get(name) {
            per_model.extend(listed.clone());
        }
        per_model
            .into_iter()
            .map(|(model, efforts)| ModelEfforts { model, efforts })
            .collect()
    }

    fn offer(&self, name: &str, loaded: &Loaded) -> Offer {
        let Loaded::Usable(definition) = loaded else {
            return Offer::default();
        };
        let listed = self.listed_models().get(name).cloned();
        offer::split(
            &definition.profile.shown_name,
            &definition.profile.models,
            listed.as_deref(),
            &self.model_names(name),
        )
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn listed_efforts(&self) -> MutexGuard<'_, BTreeMap<String, BTreeMap<String, Vec<String>>>> {
        self.listed_efforts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn listed_names(&self) -> MutexGuard<'_, BTreeMap<String, ModelNames>> {
        self.listed_names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn listed_models(&self) -> MutexGuard<'_, BTreeMap<String, Vec<String>>> {
        self.listed_models
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn remember(registry: &mut Registry, name: &str, problem: Option<NotReady>) {
    match problem {
        Some(problem) => registry.problems.insert(name.to_string(), problem),
        None => registry.problems.remove(name),
    };
}

fn snapshot_of(registry: &Registry, name: &str) -> Option<Snapshot> {
    let loaded = registry.profiles.get(name)?.clone();
    let activity = if registry.fetching.contains_key(name) {
        Activity::Fetching
    } else {
        Activity::Idle
    };
    Some(Snapshot {
        name: name.to_string(),
        loaded,
        activity,
        problem: registry.problems.get(name).cloned(),
    })
}

fn changed_names(old: &Profiles, new: &Profiles) -> Vec<String> {
    let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    names
        .into_iter()
        .filter(|name| old.get(*name) != new.get(*name))
        .cloned()
        .collect()
}

fn with_its_modes(plan: StartPlan, modes: Option<&Modes>) -> StartPlan {
    match modes {
        Some(modes) => delivery::apply(
            plan,
            &Delivery {
                env: modes.env.clone(),
                ..Delivery::default()
            },
        ),
        None => plan,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn agents_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Agents) {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("agents")).unwrap();
        for (name, text) in files {
            fs::write(home.path().join("agents").join(name), text).unwrap();
        }
        let agents = Agents::new(home.path(), &home.path().join("cache"), Vec::new());
        agents.reload();
        (home, agents)
    }

    #[test]
    fn a_reload_names_the_agents_that_changed() {
        let (home, agents) = agents_with(&[
            ("a.yaml", "name: a\nstart:\n    command: a\n"),
            ("b.yaml", "name: b\nstart:\n    command: b\n"),
        ]);
        fs::write(
            home.path().join("agents/a.yaml"),
            "name: a\nstart:\n    command: a2\n",
        )
        .unwrap();
        fs::write(
            home.path().join("agents/c.yaml"),
            "name: c\nstart:\n    command: c\n",
        )
        .unwrap();
        assert_eq!(agents.reload(), ["a", "c"]);
        assert!(agents.reload().is_empty());
    }

    #[test]
    fn a_changed_profile_forgets_its_problem() {
        let (home, agents) = agents_with(&[("a.yaml", "name: a\nstart:\n    command: a\n")]);
        agents.end_fetch(
            "a",
            Some(NotReady {
                state: AgentState::Broken,
                reason: "bad".to_string(),
                details: None,
            }),
        );
        assert!(agents.snapshot("a").unwrap().problem.is_some());
        fs::write(
            home.path().join("agents/a.yaml"),
            "name: a\nstart:\n    command: b\n",
        )
        .unwrap();
        agents.reload();
        assert!(agents.snapshot("a").unwrap().problem.is_none());
    }

    #[test]
    fn lists_the_repo_config_of_each_profile_that_has_one() {
        let (_home, agents) = agents_with(&[
            (
                "a.yaml",
                "name: a\nshown_name: Agent A\nstart:\n    command: a\nrepo_config: [.a/settings.json]\n",
            ),
            ("b.yaml", "name: b\nstart:\n    command: b\n"),
            (
                "c.yaml",
                "name: c\nstart:\n    command: c\nrepo_config: [.c]\n",
            ),
        ]);
        assert_eq!(
            agents.repo_config(),
            [
                AgentConfig {
                    shown_name: "Agent A".to_string(),
                    paths: vec![".a/settings.json".to_string()],
                },
                AgentConfig {
                    shown_name: "c".to_string(),
                    paths: vec![".c".to_string()],
                },
            ]
        );
    }

    #[test]
    fn one_fetch_at_a_time() {
        let (_home, agents) = agents_with(&[("a.yaml", "name: a\nstart:\n    command: a\n")]);
        let switch = agents.begin_fetch("a").unwrap();
        assert!(agents.begin_fetch("a").is_none());
        assert_eq!(agents.snapshot("a").unwrap().activity, Activity::Fetching);
        agents.stop_fetch("a");
        assert!(switch.is_stopped());
        agents.end_fetch("a", None);
        assert_eq!(agents.snapshot("a").unwrap().activity, Activity::Idle);
    }

    #[test]
    fn a_failed_start_check_marks_the_agent_broken() {
        let (_home, agents) = agents_with(&[(
            "fake.yaml",
            "name: fake\nstart:\n    command: /bin/sh\n    sha256: \"0000000000000000000000000000000000000000000000000000000000000000\"\n",
        )]);
        let error = agents.start_plan("fake", &AgentEnv::default()).unwrap_err();
        assert_eq!(error.state, AgentState::Broken);
        let agent = agents.describe(&agents.snapshot("fake").unwrap(), &AgentEnv::default());
        assert_eq!(agent.state, AgentState::Broken);
    }

    #[test]
    fn a_passing_start_check_clears_the_problem() {
        let (_home, agents) =
            agents_with(&[("sh.yaml", "name: sh\nstart:\n    command: /bin/sh\n")]);
        agents.end_fetch(
            "sh",
            Some(NotReady {
                state: AgentState::Broken,
                reason: "bad".to_string(),
                details: None,
            }),
        );
        agents.start_plan("sh", &AgentEnv::default()).unwrap();
        assert!(agents.snapshot("sh").unwrap().problem.is_none());
    }

    #[test]
    fn an_unknown_agent_has_no_start_plan() {
        let (_home, agents) = agents_with(&[]);
        assert!(agents.start_plan("nobody", &AgentEnv::default()).is_err());
    }

    fn efforts_for(model: &str, efforts: &[&str]) -> ModelEfforts {
        ModelEfforts {
            model: model.to_string(),
            efforts: efforts.iter().map(|effort| effort.to_string()).collect(),
        }
    }

    #[test]
    fn keeps_the_efforts_each_model_listed() {
        let (_home, agents) = agents_with(&[("a.yaml", "name: a\nstart:\n    command: a\n")]);
        assert!(agents.remember_efforts("a", &[efforts_for("big", &["low", "high"])]));
        assert!(agents.remember_efforts("a", &[efforts_for("small", &[])]));
        assert!(!agents.remember_efforts("a", &[efforts_for("big", &["low", "high"])]));
        let loaded = agents.snapshot("a").unwrap().loaded;
        assert_eq!(
            agents.efforts("a", &loaded),
            [
                efforts_for("big", &["low", "high"]),
                efforts_for("small", &[])
            ]
        );
    }

    #[test]
    fn keeps_a_models_name_after_the_agent_drops_the_model() {
        let profile = "name: a\nstart:\n    command: a\nmodels: [big, small]\n";
        let (_home, agents) = agents_with(&[("a.yaml", profile)]);
        let named = |id: &str, name: &str| ModelNames::from([(id.to_string(), name.to_string())]);
        assert!(agents.remember_model_names("a", &named("big", "Big 2")));
        assert!(!agents.remember_model_names("a", &named("big", "Big 2")));
        assert!(agents.remember_model_names("a", &named("small", "Small 1")));
        agents.remember_models("a", Some(vec!["small".to_string()]));
        let listed = agents.describe(&agents.snapshot("a").unwrap(), &AgentEnv::default());
        assert_eq!(listed.models, ["small"]);
        assert_eq!(listed.model_names["small"], "Small 1");
        assert_eq!(listed.model_names["big"], "Big 2");
        assert_eq!(
            listed.grayed_out_models[0].reason,
            "a doesn't list the model Big 2."
        );
    }

    #[test]
    fn the_profile_fills_in_the_efforts_of_models_the_agent_hasnt_listed() {
        let profile = "name: a\nstart:\n    command: a\nmodels: [big, small]\nefforts:\n    big: [low, high]\n    small: [low]\n";
        let (_home, agents) = agents_with(&[("a.yaml", profile)]);
        let loaded = agents.snapshot("a").unwrap().loaded;
        assert_eq!(
            agents.efforts("a", &loaded),
            [
                efforts_for("big", &["low", "high"]),
                efforts_for("small", &["low"])
            ]
        );
        agents.remember_efforts("a", &[efforts_for("big", &["medium"])]);
        assert_eq!(
            agents.efforts("a", &loaded),
            [
                efforts_for("big", &["medium"]),
                efforts_for("small", &["low"])
            ]
        );
    }
}
