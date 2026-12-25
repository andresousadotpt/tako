use tako_protocol::language_server::{Language, LanguageServer, ServerState};

use super::choices::FolderKind;
use super::place::Place;
use super::pool::ServerKey;

const LANGUAGES: [Language; 2] = [Language::Rust, Language::Typescript];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionServer {
    pub key: ServerKey,
    pub place: Place,
    pub shown: LanguageServer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Readiness {
    Answers,
    WillAnswer,
    Ended,
    NeverRan,
}

impl SessionServer {
    fn readiness(&self) -> Readiness {
        match self.shown.state {
            ServerState::Running => Readiness::Answers,
            ServerState::Starting => Readiness::WillAnswer,
            ServerState::Stopped | ServerState::Failed => Readiness::Ended,
            ServerState::Ask
            | ServerState::Off
            | ServerState::Changed
            | ServerState::NotInstalled => Readiness::NeverRan,
        }
    }

    fn is_of_the_same_repo(&self, other: &SessionServer) -> bool {
        self.key.language == other.key.language && self.place.trusted_as == other.place.trusted_as
    }
}

pub fn one_for_each_repo(
    places: Vec<Place>,
    shown: impl Fn(&ServerKey) -> Option<LanguageServer>,
) -> Vec<SessionServer> {
    let mut chosen: Vec<SessionServer> = Vec::new();
    for server in servers_in(your_folders_then_the_newest_worktrees(places), shown) {
        let same_repo = chosen
            .iter_mut()
            .find(|other| server.is_of_the_same_repo(other));
        match same_repo {
            Some(other) if server.readiness() < other.readiness() => *other = server,
            Some(_) => {}
            None => chosen.push(server),
        }
    }
    chosen
}

fn your_folders_then_the_newest_worktrees(places: Vec<Place>) -> impl Iterator<Item = Place> {
    let (yours, worktrees): (Vec<Place>, Vec<Place>) = places
        .into_iter()
        .partition(|place| place.kind != FolderKind::ArmsWorktree);
    yours.into_iter().chain(worktrees.into_iter().rev())
}

fn servers_in(
    places: impl Iterator<Item = Place>,
    shown: impl Fn(&ServerKey) -> Option<LanguageServer>,
) -> impl Iterator<Item = SessionServer> {
    places.flat_map(move |place| {
        LANGUAGES
            .into_iter()
            .filter_map(|language| {
                let key = ServerKey {
                    folder: place.real_folder.clone(),
                    language,
                };
                let shown = shown(&key)?;
                Some(SessionServer {
                    key,
                    place: place.clone(),
                    shown,
                })
            })
            .collect::<Vec<_>>()
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::language_servers::server::not_asked_yet;

    fn place(folder: &str, kind: FolderKind, trusted_as: &str) -> Place {
        Place {
            folder: PathBuf::from(folder),
            real_folder: PathBuf::from(folder),
            kind,
            repo: None,
            trusted_as: PathBuf::from(trusted_as),
            session_folders: Vec::new(),
        }
    }

    fn places() -> Vec<Place> {
        vec![
            place("/web", FolderKind::YourFolder, "/web"),
            place("/api", FolderKind::YourFolder, "/api"),
            place("/arms/1", FolderKind::ArmsWorktree, "/api"),
            place("/arms/2", FolderKind::ArmsWorktree, "/api"),
        ]
    }

    fn chosen(servers: &[(&str, Language, ServerState)]) -> Vec<(PathBuf, Language)> {
        let shown = |key: &ServerKey| {
            let (_, language, state) = servers.iter().find(|(folder, language, _)| {
                key.folder == Path::new(folder) && key.language == *language
            })?;
            let place = place("/any", FolderKind::YourFolder, "/any");
            Some(LanguageServer {
                state: *state,
                ..not_asked_yet(&place, *language)
            })
        };
        one_for_each_repo(places(), shown)
            .into_iter()
            .map(|server| (server.key.folder, server.key.language))
            .collect()
    }

    #[test]
    fn your_folder_goes_before_a_worktree_of_the_same_repo() {
        let running = |folder| (folder, Language::Rust, ServerState::Running);
        let found = chosen(&[running("/arms/1"), running("/arms/2"), running("/api")]);
        assert_eq!(found, [(PathBuf::from("/api"), Language::Rust)]);
    }

    #[test]
    fn the_newest_worktree_goes_first_when_your_folder_has_no_server() {
        let running = |folder| (folder, Language::Rust, ServerState::Running);
        let found = chosen(&[running("/arms/1"), running("/arms/2")]);
        assert_eq!(found, [(PathBuf::from("/arms/2"), Language::Rust)]);
    }

    #[test]
    fn a_server_that_answers_goes_before_one_that_doesnt() {
        for state in [
            ServerState::Ask,
            ServerState::Off,
            ServerState::Stopped,
            ServerState::Starting,
        ] {
            let found = chosen(&[
                ("/api", Language::Rust, state),
                ("/arms/1", Language::Rust, ServerState::Running),
            ]);
            assert_eq!(found[0].0, PathBuf::from("/arms/1"), "{state:?}");
        }
    }

    #[test]
    fn each_repo_and_language_has_its_own_server() {
        let found = chosen(&[
            ("/api", Language::Typescript, ServerState::Running),
            ("/api", Language::Rust, ServerState::Running),
            ("/web", Language::Typescript, ServerState::Running),
        ]);
        let expected = [
            (PathBuf::from("/web"), Language::Typescript),
            (PathBuf::from("/api"), Language::Rust),
            (PathBuf::from("/api"), Language::Typescript),
        ];
        assert_eq!(found, expected);
    }
}
