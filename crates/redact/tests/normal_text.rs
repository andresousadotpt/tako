use tako_redact::redact;

const NO_VALUES: [&str; 0] = [];

const RUST_CODE: &str = r#"
pub fn api_key_from_env() -> Option<String> {
    std::env::var("API_KEY").ok()
}

fn next_token(lexer: &mut Lexer) -> Token {
    let token = lexer.advance();
    let cache_key = format!("{}:{}", token.kind, token.line);
    let password_field = form.field("password");
    let secret_name = "linear-token";
    const KEY_SIZE: usize = 32;
    tracing::debug!(%cache_key, "read token");
    token
}
"#;

const SHELL_LOG: &str = r#"
$ git log --oneline -2
83d9cd6 fix: keep the session open after a restart
d891b24 docs(adrs): add ADRs 0019 and 0020 for shipped agent profiles
$ cargo test --workspace --locked
test secrets::set_then_check ... ok
test result: ok. 42 passed; 0 failed; 0 ignored
"#;

const PROSE: &str = "The arm reads the access token from the Keychain through takod. \
Set your API key in Settings, under Integrations. The auth flow opens a browser window.";

const CONFIG: &str = r#"
[server]
host = "example.com"
port = 8080
token_url = "https://example.com/oauth/token"
auth_mode = "oauth"
password = "${keychain:linear-token}"
"#;

#[test]
fn normal_text_stays_as_it_is() {
    for text in [RUST_CODE, SHELL_LOG, PROSE, CONFIG] {
        assert_eq!(redact(text, &NO_VALUES), text);
    }
}

#[test]
fn tako_source_stays_as_it_is() {
    let sources = [
        include_str!("../../takod/src/connection.rs"),
        include_str!("../../protocol/src/client.rs"),
        include_str!("../../../docs/adrs/0006-system.md"),
    ];
    for text in sources {
        assert_eq!(redact(text, &NO_VALUES), text);
    }
}
