use serde_json::Value;

pub const SETTING: &str = "inlay_hints";
const ON: &str = "on";
const OFF: &str = "off";

pub fn from_setting(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(is_on)) => *is_on,
        Some(value) => match value.as_str() {
            Some(ON) => true,
            Some(OFF) => false,
            _ => {
                tracing::warn!(?value, "tako can't read {SETTING}, so it's off");
                false
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn hints_show_only_when_you_turn_them_on() {
        for on in [json!("on"), json!(true)] {
            assert!(from_setting(Some(&on)), "{on}");
        }
        for off in [
            json!("off"),
            json!(false),
            json!("yes"),
            json!(1),
            json!(null),
        ] {
            assert!(!from_setting(Some(&off)), "{off}");
        }
        assert!(!from_setting(None));
    }
}
