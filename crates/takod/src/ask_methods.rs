use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_crash::hide_home;
use tako_protocol::RpcError;
use tako_protocol::ask::{ErrorAskParams, ErrorAskResult, FirstMessage};
use tako_protocol::notifier::About;
use tako_redact::{REDACTED, redact, redact_counted};

use crate::ask::report;
use crate::ask::template::{self, ErrorReport};
use crate::daemon::Daemon;
use crate::params::field;
use crate::scratch;
use crate::session_methods;
use crate::sessions::{check_folders, title};

pub async fn ask(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ErrorAskResult, RpcError> {
    let params = ErrorAskParams {
        source: field(params.as_ref(), "source")?,
        shown: field(params.as_ref(), "shown")?,
        folder: field(params.as_ref(), "folder")?,
    };
    if let Some(folder) = &params.folder {
        check_folders(std::slice::from_ref(folder))?;
    }
    let mut report = report::fill(
        &daemon,
        &params.source,
        &params.shown,
        params.folder.as_deref(),
    )?;
    if params.folder.is_some() {
        report.folder = params.folder;
    }
    let is_yours = |folder: &PathBuf| !scratch::holds(&daemon.config().home, folder);
    let folder = report.folder.clone().filter(is_yours);
    let known_values = daemon.secret_values();
    let title = title::about_an_error(&report.headline, &known_values);
    let message = first_message(report, &known_values, env::home_dir().as_deref());
    let removed = message.removed;
    let opening = Arc::clone(&daemon);
    let session =
        session_methods::in_background(move || opening.open_session_to_ask(folder, message, title))
            .await??;
    session_methods::opened(&daemon, session.clone());
    let shown = daemon.show_in_app(About::Session(session.clone())).await;
    Ok(ErrorAskResult {
        session,
        shown,
        removed,
    })
}

fn first_message(
    mut report: ErrorReport,
    known_values: &[String],
    user_home: Option<&Path>,
) -> FirstMessage {
    report.output = redact(&report.output, known_values);
    let rendered = template::render(&report);
    let removed_before = rendered.matches(REDACTED).count();
    let redacted = redact_counted(&rendered, known_values);
    let removed = removed_before + redacted.removed;
    FirstMessage {
        text: hide_home(&redacted.text, user_home),
        removed: u32::try_from(removed).unwrap_or(u32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample;
    use time::macros::datetime;

    use super::*;

    const HOME: &str = "/Users/example";

    fn report(message: &str, output: String) -> ErrorReport {
        ErrorReport {
            headline: "The arm “fake-1” failed.".to_string(),
            what: "the arm fake-1 in the session api".to_string(),
            at: datetime!(2026-12-21 10:42 +1),
            command: None,
            exit_code: None,
            duration: None,
            message: message.to_string(),
            folder: Some(Path::new(HOME).join("repos/api")),
            repo: None,
            branch: None,
            files: Vec::new(),
            steps: Vec::new(),
            versions: Vec::new(),
            output,
        }
    }

    fn message(report: ErrorReport, known_values: &[String]) -> FirstMessage {
        first_message(report, known_values, Some(Path::new(HOME)))
    }

    #[test]
    fn every_part_is_redacted_and_counted() {
        let token = sample::github_token();
        let value = sample::password();
        let report = report(&format!("Can't use {token}."), format!("KEY {value}\n"));
        let message = message(report, std::slice::from_ref(&value));
        assert!(!message.text.contains(&token));
        assert!(!message.text.contains(&value));
        assert_eq!(message.text.matches(REDACTED).count(), 2);
        assert_eq!(message.removed, 2);
        assert!(message.text.contains("Folder: ~/repos/api"));
    }

    #[test]
    fn a_secret_takod_removed_before_counts_too() {
        let output = format!("GIT_TOKEN={REDACTED}\nexit 1\n");
        let message = message(report("fake stopped.", output), &[]);
        assert_eq!(message.removed, 1);
        assert_eq!(message.text.matches(REDACTED).count(), 1);
    }

    #[test]
    fn a_secret_the_log_cuts_in_half_is_removed_whole() {
        let key = sample::private_key_block();
        let last_line_of_the_body = key.lines().nth(4).unwrap().to_string();
        let lines = "line\n".repeat(template::LOG_LINES - 2);
        let message = message(report("fake stopped.", format!("{key}\n{lines}")), &[]);
        assert!(!message.text.contains(&last_line_of_the_body));
    }

    #[test]
    fn a_message_with_no_secret_counts_none() {
        let message = message(report("fake stopped.", "exit 1".to_string()), &[]);
        assert_eq!(message.removed, 0);
    }
}
