use agent_client_protocol::v1::schema::{
    SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelect,
    SessionConfigSelectOption,
};
use serde::Deserialize;
use serde_json::Value;

pub const SET_MODEL: &str = "session/set_model";
const OPTION_ID: &str = "tako-older-models";
const OPTION_NAME: &str = "Model";
const FIELD: &str = "models";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OlderModels {
    available_models: Vec<OlderModel>,
    current_model_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OlderModel {
    model_id: String,
    name: String,
}

pub fn as_an_option(answer: &Value) -> Option<SessionConfigOption> {
    let models = OlderModels::deserialize(answer.get(FIELD)?).ok()?;
    let choices: Vec<SessionConfigSelectOption> = models
        .available_models
        .into_iter()
        .map(|model| SessionConfigSelectOption::new(model.model_id, model.name))
        .collect();
    let select = SessionConfigSelect::new(models.current_model_id, choices);
    let option =
        SessionConfigOption::new(OPTION_ID, OPTION_NAME, SessionConfigKind::Select(select));
    Some(option.category(SessionConfigOptionCategory::Model))
}

pub fn is_the_option(id: &str) -> bool {
    id == OPTION_ID
}

pub fn switched_to(model: &str, options: &[SessionConfigOption]) -> Vec<SessionConfigOption> {
    let mut options = options.to_vec();
    for option in &mut options {
        if let SessionConfigKind::Select(select) = &mut option.kind
            && is_the_option(&option.id.0)
        {
            select.current_value = model.to_string().into();
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::acp::model::{current_value, model_option, names, values};

    #[test]
    fn the_older_list_reads_like_a_model_option() {
        let answer = json!({ "models": {
            "currentModelId": "auto",
            "availableModels": [
                { "modelId": "auto", "name": "Auto", "description": "Picks one" },
                { "modelId": "flash", "name": "Flash" },
            ],
        }});
        let options = [as_an_option(&answer).unwrap()];
        let model = model_option(&options).unwrap();
        assert_eq!(values(model), ["auto", "flash"]);
        assert_eq!(names(model)["flash"], "Flash");
        assert_eq!(current_value(model).as_deref(), Some("auto"));
        let switched = switched_to("flash", &options);
        assert_eq!(current_value(&switched[0]).as_deref(), Some("flash"));
    }

    #[test]
    fn an_answer_with_no_list_gives_no_option() {
        assert!(as_an_option(&json!({})).is_none());
        assert!(as_an_option(&json!({ "models": null })).is_none());
        assert!(as_an_option(&json!({ "models": { "currentModelId": "auto" } })).is_none());
    }
}
