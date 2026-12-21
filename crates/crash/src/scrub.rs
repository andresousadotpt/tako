use std::path::Path;

const HOME_MARK: &str = "~";

pub fn scrub(text: &str, known_values: &[String], user_home: Option<&Path>) -> String {
    hide_home(&tako_redact::redact(text, known_values), user_home)
}

pub fn hide_home(text: &str, user_home: Option<&Path>) -> String {
    match user_home
        .and_then(Path::to_str)
        .filter(|home| home.len() > 1)
    {
        Some(home) => replace_home(text, home),
        None => text.to_string(),
    }
}

fn replace_home(text: &str, home: &str) -> String {
    let mut replaced = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(home) {
        let after = &rest[start + home.len()..];
        replaced.push_str(&rest[..start]);
        if continues_a_name(after) {
            replaced.push_str(home);
        } else {
            replaced.push_str(HOME_MARK);
        }
        rest = after;
    }
    replaced.push_str(rest);
    replaced
}

fn continues_a_name(after: &str) -> bool {
    after
        .chars()
        .next()
        .is_some_and(|next| next.is_alphanumeric() || next == '_')
}

#[cfg(test)]
mod tests {
    use tako_redact::REDACTED;
    use tako_testkit::sample;

    use super::*;

    const HOME: &str = "/Users/example";

    fn home() -> Option<&'static Path> {
        Some(Path::new(HOME))
    }

    #[test]
    fn the_home_folder_becomes_a_tilde() {
        let text = "at /Users/example/repos/tako/src/main.rs:3\nin /Users/example";
        assert_eq!(
            scrub(text, &[], home()),
            "at ~/repos/tako/src/main.rs:3\nin ~"
        );
    }

    #[test]
    fn a_longer_name_that_starts_like_the_home_stays() {
        let text = "/Users/examples/file";
        assert_eq!(scrub(text, &[], home()), text);
    }

    #[test]
    fn a_rule_match_is_redacted() {
        let token = sample::github_token();
        let scrubbed = scrub(&format!("token {token} leaked"), &[], None);
        assert!(!scrubbed.contains(&token));
        assert!(scrubbed.contains(REDACTED));
    }

    #[test]
    fn a_known_value_is_redacted() {
        let known = vec!["plain-words-no-rule".to_string()];
        let scrubbed = scrub("value plain-words-no-rule here", &known, None);
        assert_eq!(scrubbed, format!("value {REDACTED} here"));
    }
}
