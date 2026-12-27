pub mod offer;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::model::{ModelSetting, ModelSource};

use crate::daemon::Daemon;
use crate::sessions::file::SessionFile;

pub const MODEL_KEY: &str = "model";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Levels(BTreeMap<ModelSource, ModelSetting>);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved {
    pub setting: ModelSetting,
    pub from: ModelSource,
}

impl Levels {
    pub fn with(mut self, source: ModelSource, setting: Option<ModelSetting>) -> Levels {
        if let Some(setting) = setting {
            self.0.insert(source, setting);
        }
        self
    }

    pub fn or(self, source: ModelSource, setting: Option<ModelSetting>) -> Levels {
        if self.0.contains_key(&source) {
            self
        } else {
            self.with(source, setting)
        }
    }

    pub fn with_session(self, daemon: &Daemon, file: &SessionFile) -> Levels {
        self.with(ModelSource::Session, file.model.clone())
            .with(ModelSource::You, your_default(daemon))
    }

    pub fn resolve(self) -> Option<Resolved> {
        self.0
            .into_iter()
            .next()
            .map(|(from, setting)| Resolved { setting, from })
    }
}

pub fn your_default(daemon: &Daemon) -> Option<ModelSetting> {
    let settings = daemon.settings();
    let value = settings.values.get(MODEL_KEY)?;
    serde_json::from_value(value.clone())
        .inspect_err(|_| tracing::warn!(%value, "model in settings.yaml isn't a model setting"))
        .ok()
}

pub fn for_arm(
    agent: &str,
    levels: Levels,
    shown_name: impl Fn(&str) -> String,
) -> Result<Option<Resolved>, RpcError> {
    let resolved = levels.resolve();
    match &resolved {
        Some(Resolved {
            setting: ModelSetting {
                agent: Some(other), ..
            },
            from,
        }) if other != agent => Err(RpcError::model_for_another_agent(
            agent, other, *from, shown_name,
        )),
        _ => Ok(resolved),
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::code;

    use super::*;

    fn named(name: &str) -> Option<ModelSetting> {
        Some(ModelSetting {
            agent: None,
            name: Some(name.to_string()),
            effort: None,
        })
    }

    fn levels(sources: &[ModelSource]) -> Levels {
        sources.iter().fold(Levels::default(), |levels, source| {
            levels.with(*source, named(source.name()))
        })
    }

    fn winner(sources: &[ModelSource]) -> Option<ModelSource> {
        levels(sources).resolve().map(|resolved| resolved.from)
    }

    #[test]
    fn the_first_level_that_sets_a_model_wins_for_every_mix() {
        let all = [
            ModelSource::Arm,
            ModelSource::LoopStage,
            ModelSource::Loop,
            ModelSource::Session,
            ModelSource::You,
        ];
        for mask in 0u32..(1 << all.len()) {
            let set: Vec<ModelSource> = all
                .iter()
                .enumerate()
                .filter(|(index, _)| mask & (1 << index) != 0)
                .map(|(_, source)| *source)
                .collect();
            assert_eq!(winner(&set), set.first().copied(), "levels {set:?}");
        }
    }

    #[test]
    fn takes_the_whole_setting_from_one_level() {
        let arm = ModelSetting {
            agent: None,
            name: Some("small".to_string()),
            effort: None,
        };
        let session = Some(ModelSetting {
            agent: None,
            name: Some("big".to_string()),
            effort: Some("high".to_string()),
        });
        let resolved = for_arm(
            "fake",
            Levels::default()
                .with(ModelSource::Arm, Some(arm.clone()))
                .with(ModelSource::Session, session),
            str::to_string,
        )
        .unwrap()
        .unwrap();
        assert_eq!(resolved.setting, arm);
        assert_eq!(resolved.from, ModelSource::Arm);
    }

    #[test]
    fn no_level_means_the_agent_picks() {
        assert_eq!(
            for_arm("fake", Levels::default(), str::to_string).unwrap(),
            None
        );
    }

    #[test]
    fn a_setting_for_another_agent_is_refused() {
        let shown = |agent: &str| match agent {
            "codex" => "Codex".to_string(),
            other => other.to_string(),
        };
        let session = Some(ModelSetting {
            agent: Some("codex".to_string()),
            name: None,
            effort: None,
        });
        let error = for_arm(
            "fake",
            Levels::default().with(ModelSource::Session, session),
            shown,
        )
        .unwrap_err();
        assert_eq!(error.code, code::MODEL_NOT_OFFERED);
        assert_eq!(
            error.message,
            "The model setting from the session is for Codex, but this arm runs on fake."
        );
    }

    #[test]
    fn a_setting_for_the_same_agent_is_kept() {
        let you = Some(ModelSetting {
            agent: Some("fake".to_string()),
            name: Some("small".to_string()),
            effort: None,
        });
        let resolved = for_arm(
            "fake",
            Levels::default().with(ModelSource::You, you),
            str::to_string,
        )
        .unwrap()
        .unwrap();
        assert_eq!(resolved.from, ModelSource::You);
    }
}
