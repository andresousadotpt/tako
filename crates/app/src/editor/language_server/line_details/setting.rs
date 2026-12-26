use serde_json::Value;

use crate::on_off::{self, OnOff};

pub const INLAY_HINTS: &str = "inlay_hints";
pub const SEMANTIC_COLORS: &str = "semantic_colors";
pub fn is_on(name: &str, value: Option<&Value>) -> bool {
    match on_off::read(value) {
        OnOff::NotSet => false,
        OnOff::Is(is_on) => is_on,
        OnOff::CantRead => {
            tracing::warn!(?value, "tako can't read {name}, so it's off");
            false
        }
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
