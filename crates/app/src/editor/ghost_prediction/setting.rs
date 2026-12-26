use serde_json::Value;

pub const SETTING: &str = "ghost_prediction";
const ON: &str = "on";
const OFF: &str = "off";

pub fn is_on(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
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
    fn it_is_on_until_you_turn_it_off() {
        for on in [json!("on"), json!(true), json!(null)] {
            assert!(is_on(Some(&on)), "{on}");
        }
        assert!(is_on(None));
        for off in [json!("off"), json!(false), json!("of"), json!(1)] {
            assert!(!is_on(Some(&off)), "{off}");
        }
    }
}
