use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct HostText {
    exact: String,
    pub shown: String,
}

impl HostText {
    pub fn new(exact: &str, known_values: &[String]) -> HostText {
        HostText {
            exact: exact.to_string(),
            shown: tako_redact::redact(exact, known_values),
        }
    }

    pub fn exact_to_send_back(&self) -> &str {
        &self.exact
    }
}

impl fmt::Debug for HostText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.shown.fmt(formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_debug_print_holds_no_secret() {
        let text = HostText::new("Use blue-door to test", &["blue-door".to_string()]);
        assert_eq!(format!("{text:?}"), "\"Use [REDACTED] to test\"");
        assert_eq!(text.exact_to_send_back(), "Use blue-door to test");
    }
}
