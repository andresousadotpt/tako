use serde_json::Value;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CrashReports {
    #[default]
    Ask,
    Always,
    Never,
}

impl CrashReports {
    pub const KEY: &str = "crash_reports";

    pub fn from_settings(values: &Value) -> CrashReports {
        match values.get(CrashReports::KEY).and_then(Value::as_str) {
            Some("always") => CrashReports::Always,
            Some("never") => CrashReports::Never,
            _ => CrashReports::Ask,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_each_value() {
        let read = |value: &str| CrashReports::from_settings(&json!({"crash_reports": value}));
        assert_eq!(read("ask"), CrashReports::Ask);
        assert_eq!(read("always"), CrashReports::Always);
        assert_eq!(read("never"), CrashReports::Never);
    }

    #[test]
    fn a_missing_or_unknown_value_asks() {
        assert_eq!(CrashReports::from_settings(&json!({})), CrashReports::Ask);
        assert_eq!(
            CrashReports::from_settings(&json!({"crash_reports": "sometimes"})),
            CrashReports::Ask
        );
        assert_eq!(
            CrashReports::from_settings(&json!({"crash_reports": true})),
            CrashReports::Ask
        );
    }
}
