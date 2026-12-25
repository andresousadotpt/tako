use serde_json::Value;

pub const INLAY_HINTS: &str = "inlay_hints";
pub const SEMANTIC_COLORS: &str = "semantic_colors";
const ON: &str = "on";
const OFF: &str = "off";

pub fn is_on(name: &str, value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(is_on)) => *is_on,
        Some(value) => match value.as_str() {
            Some(ON) => true,
            Some(OFF) => false,
            _ => {
                tracing::warn!(?value, "tako can't read {name}, so it's off");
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
    fn a_detail_shows_only_when_you_turn_it_on() {
        for on in [json!("on"), json!(true)] {
            assert!(is_on(INLAY_HINTS, Some(&on)), "{on}");
        }
        for off in [
            json!("off"),
            json!(false),
            json!("yes"),
            json!(1),
            json!(null),
        ] {
            assert!(!is_on(INLAY_HINTS, Some(&off)), "{off}");
        }
        assert!(!is_on(INLAY_HINTS, None));
    }
}
