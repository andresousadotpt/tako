use std::path::Path;

use tako_protocol::types::{SessionId, SessionSummary};
use tako_terminal::visible;

pub fn title(summary: &SessionSummary) -> String {
    visible(&exact_title(summary))
}

pub fn exact_title(summary: &SessionSummary) -> String {
    summary
        .title
        .shown()
        .map_or_else(|| folder_names(summary), str::to_string)
}

pub fn title_without_yours(summary: &SessionSummary) -> String {
    let given = summary.title.given.as_ref();
    let title = given.map_or_else(|| folder_names(summary), |given| given.text.clone());
    visible(&title)
}

pub fn names_to_search(summary: &SessionSummary) -> Vec<String> {
    let mut names = vec![title(summary), folder_names(summary)];
    names.dedup();
    names
}

fn folder_names(summary: &SessionSummary) -> String {
    let names: Vec<String> = summary
        .folders
        .iter()
        .map(|folder| folder_name(folder))
        .collect();
    if names.is_empty() {
        summary.session.to_string()
    } else {
        names.join(", ")
    }
}

pub fn title_of(session: &SessionId, sessions: &[SessionSummary]) -> String {
    sessions
        .iter()
        .find(|summary| &summary.session == session)
        .map_or_else(|| session.to_string(), title)
}

pub fn folder_name(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::types::{GivenTitle, SessionState, SessionTitle, TitleFrom};

    use super::*;

    fn summary(id: &str, folders: &[&str]) -> SessionSummary {
        SessionSummary {
            session: SessionId(id.to_string()),
            title: SessionTitle::default(),
            folders: folders.iter().map(PathBuf::from).collect(),
            state: SessionState::Done,
            waits_for: None,
            pull_requests_ended: None,
        }
    }

    #[test]
    fn a_session_title_lists_its_folder_names() {
        let session = summary(
            "1",
            &["/Users/example/repos/api", "/Users/example/repos/web"],
        );
        assert_eq!(title(&session), "api, web");
    }

    fn titled(yours: Option<&str>, given: Option<&str>) -> SessionSummary {
        SessionSummary {
            title: SessionTitle {
                yours: yours.map(str::to_string),
                given: given.map(|text| GivenTitle {
                    text: text.to_string(),
                    from: TitleFrom::Prompt,
                }),
            },
            ..summary("1", &["/Users/example/repos/api"])
        }
    }

    #[test]
    fn your_title_comes_before_the_prompt_and_the_folders() {
        assert_eq!(title(&titled(None, Some("Add retry"))), "Add retry");
        let renamed = titled(Some("Retry"), Some("Add retry"));
        assert_eq!(title(&renamed), "Retry");
        assert_eq!(title_without_yours(&renamed), "Add retry");
        assert_eq!(title_without_yours(&titled(Some("Retry"), None)), "api");
    }

    #[test]
    fn a_title_shows_its_hidden_characters_and_the_exact_one_keeps_them() {
        let renamed = titled(Some("Re\u{200b}try"), None);
        assert_eq!(title(&renamed), "Re<U+200B>try");
        assert_eq!(exact_title(&renamed), "Re\u{200b}try");
    }

    #[test]
    fn a_session_is_found_by_its_title_and_its_folder_names() {
        let named = titled(None, Some("Add retry"));
        assert_eq!(names_to_search(&named), ["Add retry", "api"]);
        assert_eq!(names_to_search(&titled(None, None)), ["api"]);
    }

    #[test]
    fn a_session_with_no_folders_shows_its_id() {
        assert_eq!(title(&summary("7", &[])), "7");
    }
}
