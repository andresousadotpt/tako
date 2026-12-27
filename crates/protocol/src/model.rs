use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::types::{Empty, SessionId};
use crate::{code, method};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSetting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    Task,
    Arm,
    LoopStage,
    Loop,
    Session,
    You,
}

impl ModelSource {
    pub fn name(self) -> &'static str {
        match self {
            ModelSource::Task => "this task",
            ModelSource::Arm => "the arm",
            ModelSource::LoopStage => "the loop stage",
            ModelSource::Loop => "the loop",
            ModelSource::Session => "the session",
            ModelSource::You => "your default",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSetModelParams {
    pub session: SessionId,
    pub model: Option<ModelSetting>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmModel {
    pub arm: ArmId,
    pub agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub from: Option<ModelSource>,
    pub reason: Option<String>,
    pub grayed_out: Vec<GrayedOutModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrayedOutModel {
    pub model: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEfforts {
    pub model: String,
    pub efforts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelNotOfferedData {
    pub agent: String,
    pub from: ModelSource,
}

impl RpcError {
    pub fn model_for_another_agent(
        arm_agent: &str,
        setting_agent: &str,
        from: ModelSource,
        shown_name: impl Fn(&str) -> String,
    ) -> RpcError {
        let message = format!(
            "The model setting from {} is for {}, but this arm runs on {}.",
            from.name(),
            shown_name(setting_agent),
            shown_name(arm_agent)
        );
        RpcError::new(code::MODEL_NOT_OFFERED, message).with_data(ModelNotOfferedData {
            agent: setting_agent.to_string(),
            from,
        })
    }
}

impl Client {
    pub fn set_session_model(
        &self,
        session: &SessionId,
        model: Option<ModelSetting>,
    ) -> Result<Empty, CallError> {
        let params = SessionSetModelParams {
            session: session.clone(),
            model,
        };
        self.call_with(method::SESSION_SET_MODEL, &params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_task_comes_first_and_your_default_last() {
        let mut sources = [
            ModelSource::You,
            ModelSource::Session,
            ModelSource::Loop,
            ModelSource::LoopStage,
            ModelSource::Arm,
            ModelSource::Task,
        ];
        sources.sort();
        assert_eq!(
            sources,
            [
                ModelSource::Task,
                ModelSource::Arm,
                ModelSource::LoopStage,
                ModelSource::Loop,
                ModelSource::Session,
                ModelSource::You,
            ]
        );
    }

    #[test]
    fn a_setting_leaves_out_the_fields_you_left_out() {
        let setting = ModelSetting {
            name: Some("sonnet".to_string()),
            ..ModelSetting::default()
        };
        assert_eq!(
            serde_json::to_string(&setting).unwrap(),
            r#"{"name":"sonnet"}"#
        );
    }
}
