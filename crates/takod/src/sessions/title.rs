use tako_protocol::types::{GivenTitle, SessionTitle, TitleFrom};
use tako_redact::redact;

use super::file::SessionFile;
use crate::story::plain_text;

pub const MAX_TITLE: usize = 200;
const ASK_AN_AGENT: &str = "Ask an agent";

pub fn of(file: &SessionFile) -> SessionTitle {
    SessionTitle {
        yours: file.title.clone(),
        given: about_the_error(file)
            .or_else(|| of_the_pull_request(file))
            .or_else(|| from_the_prompt(file)),
    }
}

fn about_the_error(file: &SessionFile) -> Option<GivenTitle> {
    Some(GivenTitle {
        text: file.error_title.clone()?,
        from: TitleFrom::Error,
    })
}

fn of_the_pull_request(file: &SessionFile) -> Option<GivenTitle> {
    let theirs = file.pull_request.as_ref()?;
    let link = &theirs.link;
    Some(GivenTitle {
        text: theirs.done().map_or_else(
            || format!("{} #{}", link.project, link.number),
            |read| read.title.clone(),
        ),
        from: TitleFrom::PullRequest,
    })
}

fn from_the_prompt(file: &SessionFile) -> Option<GivenTitle> {
    Some(GivenTitle {
        text: first_line(file.first_prompt.as_deref()?)?.to_string(),
        from: TitleFrom::Prompt,
    })
}

pub fn from_you(typed: &str, known_values: &[impl AsRef<str>]) -> Option<String> {
    let redacted = redact(typed, known_values);
    plain_text(first_line(&redacted)?, MAX_TITLE, known_values)
}

pub fn about_an_error(headline: &str, known_values: &[impl AsRef<str>]) -> Option<String> {
    let about = format!("{ASK_AN_AGENT}: {}", headline.trim_end_matches('.'));
    from_you(&about, known_values)
}

fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

#[cfg(test)]
mod tests {
    use tako_protocol::pull_request::link::PullRequestLink;
    use tako_protocol::types::SessionId;
    use tako_testkit::sample;

    use super::*;
    use crate::sessions::DEFAULT_MODE;
    use crate::sessions::pull_request::PullRequestRecord;

    const NO_VALUES: [&str; 0] = [];

    fn file() -> SessionFile {
        SessionFile::new(SessionId("api".to_string()), DEFAULT_MODE, Vec::new())
    }

    #[test]
    fn a_new_session_has_no_title() {
        assert_eq!(of(&file()), SessionTitle::default());
    }

    #[test]
    fn the_given_title_is_the_first_line_of_the_first_prompt() {
        let file = SessionFile {
            first_prompt: Some("\n  Add retry to sync client \nIt fails on Wi-Fi.".to_string()),
            ..file()
        };
        let title = of(&file);
        assert_eq!(title.given.as_ref().unwrap().from, TitleFrom::Prompt);
        assert_eq!(title.shown(), Some("Add retry to sync client"));
    }

    #[test]
    fn a_title_about_an_error_stays_after_the_first_prompt() {
        let headline = "Weekly stale branches failed.";
        let file = SessionFile {
            error_title: about_an_error(headline, &NO_VALUES),
            first_prompt: Some("The schedule failed.".to_string()),
            ..file()
        };
        let title = of(&file);
        assert_eq!(title.given.as_ref().unwrap().from, TitleFrom::Error);
        assert_eq!(
            title.shown(),
            Some("Ask an agent: Weekly stale branches failed")
        );
    }

    #[test]
    fn a_pull_request_names_its_session_until_you_do() {
        let link = "https://github.com/acme/sync-service/pull/88";
        let link = PullRequestLink::parse(link).unwrap();
        let file = SessionFile {
            pull_request: Some(PullRequestRecord::new(link)),
            first_prompt: Some("Is this safe?".to_string()),
            ..file()
        };
        let title = of(&file);
        assert_eq!(title.given.as_ref().unwrap().from, TitleFrom::PullRequest);
        assert_eq!(title.shown(), Some("acme/sync-service #88"));
    }

    #[test]
    fn your_title_wins_and_the_given_one_stays() {
        let file = SessionFile {
            title: from_you(" Retry sync writes ", &NO_VALUES),
            first_prompt: Some("Add retry".to_string()),
            ..file()
        };
        let title = of(&file);
        assert_eq!(title.shown(), Some("Retry sync writes"));
        assert_eq!(title.given.unwrap().text, "Add retry");
    }

    #[test]
    fn an_empty_title_is_none() {
        for typed in ["", "  ", "\n\t\n"] {
            assert_eq!(from_you(typed, &NO_VALUES), None, "{typed:?}");
        }
    }

    #[test]
    fn a_long_title_is_cut() {
        let title = from_you(&"retry ".repeat(100), &NO_VALUES).unwrap();
        assert!(title.chars().count() <= MAX_TITLE);
        assert!(title.ends_with("retry…"), "{title}");
    }

    #[test]
    fn a_secret_in_a_title_is_redacted_before_the_line_is_picked() {
        let token = sample::github_token();
        let title = from_you(&format!("Use {token}"), &NO_VALUES).unwrap();
        assert!(!title.contains(&token), "{title}");
        let key = sample::private_key_block();
        let title = from_you(&key, &NO_VALUES).unwrap();
        assert!(key.lines().all(|line| !title.contains(line)), "{title}");
    }
}
