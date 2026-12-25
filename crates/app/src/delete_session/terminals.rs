use tako_protocol::terminal::{Terminal, TerminalsRunningData};

use super::question::{
    Confirms, Note, Part, Question, QuestionKind, RepoFolders, Row, YOUR_FOLDERS_STAY,
};
use crate::labels::scratch::SCRATCH_FOLDER;
use crate::parts::repo_badge::repo_name;

const EVERY_CHANGE_IS_COMMITTED: &str = "Every change is committed.";

pub fn about_terminals(running: &TerminalsRunningData, folders: &RepoFolders) -> Question {
    let terminals = &running.terminals;
    let (why, confirm) = if terminals.len() == 1 {
        let why = "1 terminal still runs. Deleting the session stops it.";
        (why.to_string(), "Stop it and delete")
    } else {
        let count = terminals.len();
        let why = format!("{count} terminals still run. Deleting the session stops them.");
        (why, "Stop them and delete")
    };
    Question {
        parts: vec![Part {
            why,
            rows: terminals.iter().map(|one| row(one, folders)).collect(),
            also: Vec::new(),
        }],
        detail: if running.changes_committed {
            format!("{EVERY_CHANGE_IS_COMMITTED} {YOUR_FOLDERS_STAY}")
        } else {
            YOUR_FOLDERS_STAY.to_string()
        },
        confirm,
        confirms: Confirms {
            end_terminals: terminals.iter().map(|one| one.terminal.clone()).collect(),
            ..Confirms::default()
        },
        kind: QuestionKind::StopTerminals,
    }
}

fn row(terminal: &Terminal, folders: &RepoFolders) -> Row {
    let badge = folders.badge_of_folder(&terminal.folder);
    let name = if folders.is_scratch(&terminal.folder) {
        SCRATCH_FOLDER
    } else {
        repo_name(&badge)
    };
    Row {
        path: terminal.title.clone(),
        more: None,
        note: Some(Note::Folder(name.to_string())),
        badge,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::types::{SessionId, TerminalId};

    use super::*;

    fn terminal(id: &str, title: &str) -> Terminal {
        Terminal {
            terminal: TerminalId(id.to_string()),
            session: SessionId("api".to_string()),
            folder: PathBuf::from("/code/web"),
            arm: None,
            title: title.to_string(),
            program: None,
            exit: None,
        }
    }

    fn asked(titles: &[&str], changes_committed: bool) -> Question {
        let terminals = titles
            .iter()
            .enumerate()
            .map(|(index, title)| terminal(&format!("t{index}"), title))
            .collect();
        let running = TerminalsRunningData {
            terminals,
            changes_committed,
        };
        about_terminals(&running, &RepoFolders::default())
    }

    #[test]
    fn each_terminal_has_a_row_and_is_confirmed_by_its_id() {
        let question = asked(&["npm run dev", "pnpm test"], true);
        let part = &question.parts[0];
        assert_eq!(
            part.why,
            "2 terminals still run. Deleting the session stops them."
        );
        assert_eq!(part.rows[1].path, "pnpm test");
        assert_eq!(part.rows[1].note, Some(Note::Folder("web".to_string())));
        assert_eq!(question.confirm, "Stop them and delete");
        let ids = ["t0", "t1"].map(|id| TerminalId(id.to_string()));
        assert_eq!(question.confirms.end_terminals, ids);
        assert!(question.confirms.discard.is_empty());
        assert!(question.confirms.delete_anyway.is_empty());
    }

    #[test]
    fn one_terminal_reads_as_one() {
        let question = asked(&["zsh"], true);
        assert_eq!(
            question.parts[0].why,
            "1 terminal still runs. Deleting the session stops it."
        );
        assert_eq!(question.confirm, "Stop it and delete");
    }

    #[test]
    fn it_says_every_change_is_committed_only_when_it_is() {
        assert_eq!(
            asked(&["zsh"], true).detail,
            "Every change is committed. Your own repo folders stay as they are."
        );
        assert_eq!(asked(&["zsh"], false).detail, YOUR_FOLDERS_STAY);
    }
}
