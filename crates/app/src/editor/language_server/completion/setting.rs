use serde_json::Value;

pub const SETTING: &str = "completion";
const AS_YOU_TYPE: &str = "as_you_type";
const ON_REQUEST: &str = "on_request";
const OFF: &str = "off";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CompletionSetting {
    #[default]
    AsYouType,
    OnRequest,
    Off,
}

impl CompletionSetting {
    pub fn from_setting(value: Option<&Value>) -> CompletionSetting {
        match value {
            None | Some(Value::Null) => CompletionSetting::default(),
            Some(Value::Bool(false)) => CompletionSetting::Off,
            Some(value) => match value.as_str() {
                Some(AS_YOU_TYPE) => CompletionSetting::AsYouType,
                Some(ON_REQUEST) => CompletionSetting::OnRequest,
                Some(OFF) => CompletionSetting::Off,
                _ => {
                    tracing::warn!(?value, "tako can't read {SETTING}, so it uses the default");
                    CompletionSetting::default()
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_bare_off_in_yaml_is_off() {
        let read = |value: Value| CompletionSetting::from_setting(Some(&value));
        assert_eq!(read(json!(false)), CompletionSetting::Off);
        assert_eq!(read(json!("off")), CompletionSetting::Off);
        assert_eq!(read(json!("on_request")), CompletionSetting::OnRequest);
        assert_eq!(read(json!("as_you_type")), CompletionSetting::AsYouType);
    }

    #[test]
    fn a_value_tako_cant_read_is_the_default() {
        for value in [json!(true), json!("sometimes"), json!(3), Value::Null] {
            let read = CompletionSetting::from_setting(Some(&value));
            assert_eq!(read, CompletionSetting::AsYouType, "{value}");
        }
        let missing = CompletionSetting::from_setting(None);
        assert_eq!(missing, CompletionSetting::AsYouType);
    }
}
