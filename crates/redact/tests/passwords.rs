use tako_redact::redact;

const NO_VALUES: [&str; 0] = [];

#[test]
fn a_short_password_is_removed() {
    let cases = [
        ("password=ab12cd34", "password=[REDACTED]"),
        ("DB_PASSWORD='s3cr!t'", "DB_PASSWORD='[REDACTED]'"),
        ("passwd: hunter2", "passwd: [REDACTED]"),
        (
            r#"{"password": "ab12cd34"}"#,
            r#"{"password": "[REDACTED]"}"#,
        ),
        (
            "Server=db;Pwd=x9!z;User=me",
            "Server=db;Pwd=[REDACTED];User=me",
        ),
        (
            "mysql --password ab12cd34 -u me",
            "mysql --password [REDACTED] -u me",
        ),
        ("the passphrase = \"four 4\"", "the passphrase = \"four 4\""),
        ("password=pässw0rt end", "password=[REDACTED] end"),
    ];
    for (text, expected) in cases {
        assert_eq!(redact(text, &NO_VALUES), expected);
    }
}

#[test]
fn a_password_in_a_link_is_removed() {
    let cases = [
        (
            "postgres://me:pw@db:5432/app",
            "postgres://me:[REDACTED]@db:5432/app",
        ),
        ("redis://:ab12@cache", "redis://:[REDACTED]@cache"),
        (
            "https://me:${TOKEN}@example.com",
            "https://me:${TOKEN}@example.com",
        ),
        ("http://example.com:8080/@me", "http://example.com:8080/@me"),
    ];
    for (text, expected) in cases {
        assert_eq!(redact(text, &NO_VALUES), expected);
    }
}

#[test]
fn code_and_settings_about_passwords_stay_as_they_are() {
    let texts = [
        "fn sign_in(user: &str, password: &str) -> bool",
        "struct Login { password: String, pwd: u32, passcode: [u8; 32] }",
        "let password = form.field2(\"password\");",
        "login(password=user.password2, timeout=30)",
        "password = request.body.password1",
        "\"password\": \"string\"",
        "password=$DB_PASSWORD2",
        "password: ${{ secrets.DB_PASSWORD_2 }}",
        "password=<your password>",
        "password: ********",
        "PWD=/Users/example/repo2",
        "mysql --password $DB_PASSWORD2",
        "Password: at least 12 characters",
    ];
    for text in texts {
        assert_eq!(redact(text, &NO_VALUES), text);
    }
}
