use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::Value;
use tako_protocol::repo_settings::{RepoSetting, RepoSettings, RepoSettingsList};
use tako_protocol::storage::RepoId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Dial,
    Loop,
}

impl Kind {
    pub fn of(setting: &RepoSetting) -> Kind {
        match setting {
            RepoSetting::LearningDial(_) => Kind::Dial,
            RepoSetting::DefaultLoop(_) => Kind::Loop,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Kind::Dial => "learning_dial",
            Kind::Loop => "default_loop",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Own<T> {
    NotSet,
    Set(T),
    CantRead(Value),
}

impl<T: DeserializeOwned> Own<T> {
    pub fn read(value: &Value) -> Own<T> {
        match serde_json::from_value(value.clone()) {
            Ok(Some(value)) => Own::Set(value),
            Ok(None) => Own::NotSet,
            Err(_) => Own::CantRead(value.clone()),
        }
    }

    pub fn or(self, yours: T) -> T {
        match self {
            Own::Set(value) => value,
            Own::NotSet | Own::CantRead(_) => yours,
        }
    }
}

#[derive(Debug, Default)]
pub struct EveryRepo(BTreeMap<RepoId, RepoSettings>);

impl From<RepoSettingsList> for EveryRepo {
    fn from(list: RepoSettingsList) -> EveryRepo {
        let settings = list.repos.into_iter();
        EveryRepo(settings.map(|own| (own.repo.clone(), own)).collect())
    }
}

impl EveryRepo {
    pub fn of(&self, repo: &RepoId) -> Option<&RepoSettings> {
        self.0.get(repo)
    }

    pub fn value(&self, repo: &RepoId, kind: Kind) -> Value {
        let own = self.of(repo);
        let value = own.map(|own| match kind {
            Kind::Dial => &own.learning_dial,
            Kind::Loop => &own.default_loop,
        });
        value.cloned().unwrap_or_default()
    }

    pub fn put(&mut self, repo: &RepoId, setting: &RepoSetting) {
        if let Some(own) = self.0.get_mut(repo) {
            match Kind::of(setting) {
                Kind::Dial => own.learning_dial = setting.value(),
                Kind::Loop => own.default_loop = setting.value(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::repo_settings::LearningDial;

    use super::*;

    #[test]
    fn a_setting_with_no_value_takes_the_repos_own_away() {
        let repo = RepoId("github.com/acme/api".to_string());
        let mut every = EveryRepo::from(RepoSettingsList {
            repos: vec![RepoSettings {
                repo: repo.clone(),
                learning_dial: json!("learn"),
                default_loop: json!("feature"),
                error: None,
            }],
        });
        every.put(&repo, &RepoSetting::LearningDial(None));
        assert_eq!(every.value(&repo, Kind::Dial), Value::Null);
        assert_eq!(every.value(&repo, Kind::Loop), json!("feature"));
    }

    #[test]
    fn a_repos_own_value_comes_before_yours() {
        let read = |value| Own::<LearningDial>::read(&value);
        let yours = LearningDial::Ship;
        assert_eq!(read(json!("learn")).or(yours), LearningDial::Learn);
        assert_eq!(read(json!(null)).or(yours), yours);
        assert_eq!(read(json!("deep")).or(yours), yours);
        assert_eq!(read(json!("deep")), Own::CantRead(json!("deep")));
    }
}
