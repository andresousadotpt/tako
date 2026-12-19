use tako_redact::{REDACTED, redact};
use tako_testkit::sample;

const NO_VALUES: [&str; 0] = [];

fn assert_removed(name: &str, secret: &str, text: &str) {
    let redacted = redact(text, &NO_VALUES);
    assert!(
        !redacted.contains(secret),
        "the {name} is still in: {redacted}"
    );
    assert!(redacted.contains(REDACTED), "no {REDACTED} for the {name}");
}

#[test]
fn known_token_formats_are_removed() {
    let cases = [
        ("AWS access key ID", sample::aws_access_key_id()),
        ("GitHub token", sample::github_token()),
        (
            "GitHub fine-grained token",
            sample::github_fine_grained_token(),
        ),
        ("GitLab token", sample::gitlab_token()),
        ("Slack bot token", sample::slack_bot_token()),
        ("Anthropic key", sample::anthropic_key()),
        ("Stripe key", sample::stripe_key()),
        ("JWT", sample::jwt()),
    ];
    for (name, secret) in cases {
        let text = format!("The agent printed {secret} in the log.\n");
        assert_removed(name, &secret, &text);
    }
}

#[test]
fn a_private_key_block_is_removed() {
    let block = sample::private_key_block();
    let text = format!("cat id_rsa\n{block}\n$ ");
    let redacted = redact(&text, &NO_VALUES);
    assert_eq!(redacted, format!("cat id_rsa\n{REDACTED}\n$ "));
}

#[test]
fn a_token_in_a_header_keeps_the_header_name() {
    let jwt = sample::jwt();
    let text = format!("Authorization: Bearer {jwt}\n");
    assert_eq!(
        redact(&text, &NO_VALUES),
        format!("Authorization: Bearer {REDACTED}\n")
    );
}

#[test]
fn a_password_in_config_is_removed_and_its_key_kept() {
    let password = sample::password();
    let text = format!("database_password = \"{password}\"\n");
    assert_eq!(
        redact(&text, &NO_VALUES),
        format!("database_password = \"{REDACTED}\"\n")
    );
}

#[test]
fn every_secret_in_a_text_is_removed() {
    let github = sample::github_token();
    let slack = sample::slack_bot_token();
    let text = format!("export GH={github}\nexport SLACK={slack}\n");
    let redacted = redact(&text, &NO_VALUES);
    assert!(!redacted.contains(&github));
    assert!(!redacted.contains(&slack));
    assert_eq!(redacted.matches(REDACTED).count(), 2);
}

#[test]
fn the_aws_documented_example_key_is_allowed() {
    let example = ["AKIA", "IOSFODNN7", "EXAMPLE"].concat();
    let text = format!("aws_access_key_id = {example}\n");
    assert_eq!(redact(&text, &NO_VALUES), text);
}

#[test]
fn store_values_are_removed_even_with_no_rule() {
    let value = "plain words the user saved";
    let text = format!("The note says: {value}.");
    assert_eq!(
        redact(&text, &[value]),
        format!("The note says: {REDACTED}.")
    );
}
