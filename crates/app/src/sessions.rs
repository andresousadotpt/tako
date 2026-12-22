use std::path::Path;

use tako_protocol::types::{RunningTerminal, SessionId, SessionSummary};

pub fn title(summary: &SessionSummary) -> String {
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

pub fn shell_list(terminals: &[RunningTerminal], sessions: &[SessionSummary]) -> String {
    terminals
        .iter()
        .map(|terminal| {
            format!(
                "{} in {}",
                terminal.title,
                title_of(&terminal.session, sessions)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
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

    use tako_protocol::types::{SessionState, TerminalId};

    use super::*;

    fn summary(id: &str, folders: &[&str]) -> SessionSummary {
        SessionSummary {
            session: SessionId(id.to_string()),
            folders: folders.iter().map(PathBuf::from).collect(),
            state: SessionState::Done,
            waits_for: None,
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

    #[test]
    fn a_session_with_no_folders_shows_its_id() {
        assert_eq!(title(&summary("7", &[])), "7");
    }

    #[test]
    fn the_shell_list_names_each_shell_and_its_session() {
        let sessions = [summary("1", &["/Users/example/repos/api"])];
        let terminals = [
            RunningTerminal {
                terminal: TerminalId("t1".to_string()),
                session: SessionId("1".to_string()),
                folder: None,
                title: "npm run dev".to_string(),
            },
            RunningTerminal {
                terminal: TerminalId("t2".to_string()),
                session: SessionId("9".to_string()),
                folder: None,
                title: "cargo watch".to_string(),
            },
        ];
        assert_eq!(
            shell_list(&terminals, &sessions),
            "npm run dev in api\ncargo watch in 9"
        );
    }
}
