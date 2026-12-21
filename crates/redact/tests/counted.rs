use tako_redact::{REDACTED, redact, redact_counted};
use tako_testkit::sample;

const NO_VALUES: [&str; 0] = [];

#[test]
fn counts_each_secret_once() {
    let github = sample::github_token();
    let slack = sample::slack_bot_token();
    let text = format!("GH={github}\nSLACK={slack}\n");
    let redacted = redact_counted(&text, &NO_VALUES);
    assert_eq!(redacted.removed, 2);
    assert_eq!(redacted.text.matches(REDACTED).count(), 2);
}

#[test]
fn two_values_side_by_side_count_as_two() {
    let redacted = redact_counted("the onetwo value", &["one", "two"]);
    assert_eq!(redacted.text, format!("the {REDACTED}{REDACTED} value"));
    assert_eq!(redacted.removed, 2);
}

#[test]
fn a_secret_in_two_places_counts_twice() {
    let redacted = redact_counted("one and one", &["one"]);
    assert_eq!(redacted.removed, 2);
}

#[test]
fn a_known_value_and_a_rule_match_in_one_place_count_as_one() {
    let token = sample::github_token();
    let redacted = redact_counted(&format!("use {token} now"), &[&token]);
    assert_eq!(redacted.text, format!("use {REDACTED} now"));
    assert_eq!(redacted.removed, 1);
}

#[test]
fn a_text_with_no_secret_counts_none() {
    let redacted = redact_counted("Nothing to see here.", &NO_VALUES);
    assert_eq!(redacted.text, "Nothing to see here.");
    assert_eq!(redacted.removed, 0);
}

#[test]
fn redact_returns_the_same_text() {
    let token = sample::github_token();
    let text = format!("use {token} and plain-words");
    let values = ["plain-words"];
    assert_eq!(redact(&text, &values), redact_counted(&text, &values).text);
}
