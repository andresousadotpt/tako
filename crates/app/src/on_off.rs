use serde_json::Value;

const ON: &str = "on";
const OFF: &str = "off";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnOff {
    NotSet,
    Is(bool),
    CantRead,
}

pub fn read(value: Option<&Value>) -> OnOff {
    match value {
        None | Some(Value::Null) => OnOff::NotSet,
        Some(Value::Bool(is_on)) => OnOff::Is(*is_on),
        Some(value) => match value.as_str() {
            Some(ON) => OnOff::Is(true),
            Some(OFF) => OnOff::Is(false),
            _ => OnOff::CantRead,
        },
    }
}
