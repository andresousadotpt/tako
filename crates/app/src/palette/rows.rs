use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui_kit_assets::IconName;
use tako_protocol::storage::ListedRepo;
use tako_protocol::types::{SessionId, SessionState, SessionSummary};
use tako_search::rank;

use crate::labels;
use crate::pages::Page;
use crate::palette::registry::{self, Now, PaletteAction};
use crate::sessions;

pub const ROWS_PER_GROUP: usize = 5;

pub struct Lists<'a> {
    pub now: &'a Now,
    pub sessions: &'a [SessionSummary],
    pub asking: &'a BTreeMap<SessionId, String>,
    pub repos: &'a [ListedRepo],
    pub home: Option<&'a Path>,
    pub linked: bool,
}

#[derive(Clone, Copy)]
pub struct ListedAction(pub &'static PaletteAction);

impl PartialEq for ListedAction {
    fn eq(&self, other: &ListedAction) -> bool {
        self.0.name == other.0.name
    }
}

impl std::fmt::Debug for ListedAction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(self.0.name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Action(ListedAction),
    Page(Page),
    Session(SessionId),
    Repo(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    Icon(IconName),
    Session(SessionState),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub pick: Pick,
    pub mark: Mark,
    pub title: String,
    pub detail: Option<String>,
    pub badges: Vec<String>,
    pub waits: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub heading: &'static str,
    pub rows: Vec<Row>,
}

impl Group {
    fn waits(&self) -> bool {
        self.rows.iter().all(|row| row.waits)
    }
}

struct Candidate {
    names: Vec<String>,
    row: Row,
}

struct Matched {
    group: Group,
    score: u32,
}

pub fn groups(query: &str, lists: &Lists) -> Vec<Group> {
    if query.trim().is_empty() {
        nothing_typed(lists)
    } else {
        matching(query, lists)
    }
}

fn nothing_typed(lists: &Lists) -> Vec<Group> {
    let (needs_you, others): (Vec<&SessionSummary>, Vec<&SessionSummary>) = lists
        .sessions
        .iter()
        .partition(|summary| summary.state == SessionState::NeedsYou);
    let first_rows = |sessions: Vec<&SessionSummary>| {
        sessions
            .into_iter()
            .take(ROWS_PER_GROUP)
            .map(|summary| session_row(summary, lists))
            .collect()
    };
    let pages = if lists.sessions.is_empty() {
        Page::ALL.map(page_row).to_vec()
    } else {
        Vec::new()
    };
    [
        (labels::NEEDS_YOU, first_rows(needs_you)),
        (labels::SESSIONS, first_rows(others)),
        (
            labels::ACTIONS,
            actions_now(lists).map(action_row).collect(),
        ),
        (labels::PAGES, pages),
    ]
    .into_iter()
    .map(|(heading, rows)| Group { heading, rows })
    .filter(|group| !group.rows.is_empty())
    .collect()
}

fn matching(query: &str, lists: &Lists) -> Vec<Group> {
    let mut matched: Vec<Matched> = [
        best(query, labels::ACTIONS, action_candidates(lists)),
        best(query, labels::PAGES, page_candidates()),
        best(query, labels::SESSIONS, session_candidates(lists)),
        best(query, labels::REPOS, repo_candidates(lists)),
    ]
    .into_iter()
    .flatten()
    .collect();
    matched.sort_by_key(|matched| (matched.group.waits(), std::cmp::Reverse(matched.score)));
    matched.into_iter().map(|matched| matched.group).collect()
}

fn best(query: &str, heading: &'static str, candidates: Vec<Candidate>) -> Option<Matched> {
    let (owners, names): (Vec<usize>, Vec<&str>) = candidates
        .iter()
        .enumerate()
        .flat_map(|(owner, candidate)| {
            candidate
                .names
                .iter()
                .map(move |name| (owner, name.as_str()))
        })
        .unzip();
    let ranked = rank(query, &names, names.len());
    let score = ranked.first()?.score;
    let mut shown: Vec<usize> = Vec::new();
    for found in ranked {
        let owner = owners[found.index];
        if !shown.contains(&owner) {
            shown.push(owner);
        }
        if shown.len() == ROWS_PER_GROUP {
            break;
        }
    }
    let rows = shown
        .into_iter()
        .map(|owner| candidates[owner].row.clone())
        .collect();
    Some(Matched {
        group: Group { heading, rows },
        score,
    })
}

fn actions_now(lists: &Lists) -> impl Iterator<Item = &'static PaletteAction> {
    registry::actions().filter(|action| action.when.is_now(lists.now))
}

fn action_candidates(lists: &Lists) -> Vec<Candidate> {
    actions_now(lists)
        .map(|action| Candidate {
            names: std::iter::once(&action.name)
                .chain(action.keywords)
                .map(|name| name.to_string())
                .collect(),
            row: action_row(action),
        })
        .collect()
}

fn action_row(action: &'static PaletteAction) -> Row {
    Row {
        pick: Pick::Action(ListedAction(action)),
        mark: Mark::Icon(action.icon),
        title: action.name.to_string(),
        detail: None,
        badges: Vec::new(),
        waits: false,
    }
}

fn page_candidates() -> Vec<Candidate> {
    Page::ALL
        .into_iter()
        .map(|page| Candidate {
            names: vec![page.label().to_string(), labels::go_to(page.label())],
            row: page_row(page),
        })
        .collect()
}

fn page_row(page: Page) -> Row {
    Row {
        pick: Pick::Page(page),
        mark: Mark::Icon(page.icon().into()),
        title: labels::go_to(page.label()),
        detail: None,
        badges: Vec::new(),
        waits: false,
    }
}

fn session_candidates(lists: &Lists) -> Vec<Candidate> {
    let mut sessions: Vec<&SessionSummary> = lists.sessions.iter().collect();
    sessions.sort_by_key(|summary| urgency(summary.state));
    sessions
        .into_iter()
        .map(|summary| Candidate {
            names: vec![sessions::title(summary)],
            row: session_row(summary, lists),
        })
        .collect()
}

fn repo_candidates(lists: &Lists) -> Vec<Candidate> {
    lists
        .repos
        .iter()
        .flat_map(|repo| {
            repo.folders.iter().map(|folder| Candidate {
                names: vec![sessions::folder_name(folder), repo.repo.0.clone()],
                row: repo_row(folder, lists),
            })
        })
        .collect()
}

fn repo_row(folder: &Path, lists: &Lists) -> Row {
    let detail = if lists.linked {
        labels::home_path(folder, lists.home)
    } else {
        labels::WAITING_FOR_TAKOD.to_string()
    };
    Row {
        pick: Pick::Repo(folder.to_path_buf()),
        mark: Mark::Icon(IconName::GitBranch),
        title: sessions::folder_name(folder),
        detail: Some(detail),
        badges: vec![folder.display().to_string()],
        waits: !lists.linked,
    }
}

fn urgency(state: SessionState) -> u8 {
    match state {
        SessionState::NeedsYou => 0,
        SessionState::Running => 1,
        SessionState::Done => 2,
    }
}

fn session_row(summary: &SessionSummary, lists: &Lists) -> Row {
    let state = match summary.state {
        SessionState::NeedsYou => labels::NEEDS_YOU,
        SessionState::Running => labels::RUNNING,
        SessionState::Done => labels::DONE,
    };
    let detail = lists
        .asking
        .get(&summary.session)
        .cloned()
        .unwrap_or_else(|| state.to_string());
    Row {
        pick: Pick::Session(summary.session.clone()),
        mark: Mark::Session(summary.state),
        title: sessions::title(summary),
        detail: Some(detail),
        badges: summary
            .folders
            .iter()
            .map(|folder| folder.display().to_string())
            .collect(),
        waits: false,
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::agent::PermissionMode;
    use tako_protocol::storage::RepoId;

    use super::*;

    fn session(folder: &str, state: SessionState) -> SessionSummary {
        SessionSummary {
            session: SessionId(folder.to_string()),
            folders: vec![PathBuf::from(format!("/Users/example/code/{folder}"))],
            state,
            waits_for: None,
        }
    }

    fn listed(query: &str, now: &Now, sessions: &[SessionSummary]) -> Vec<Group> {
        let lists = Lists {
            now,
            sessions,
            asking: &BTreeMap::new(),
            repos: &[],
            home: None,
            linked: true,
        };
        groups(query, &lists)
    }

    fn headings(groups: &[Group]) -> Vec<&'static str> {
        groups.iter().map(|group| group.heading).collect()
    }

    fn titles(group: &Group) -> Vec<&str> {
        group.rows.iter().map(|row| row.title.as_str()).collect()
    }

    #[test]
    fn nothing_typed_shows_the_five_newest_sessions() {
        let sessions: Vec<SessionSummary> = (0..8)
            .map(|index| session(&format!("repo-{index}"), SessionState::Done))
            .collect();
        let groups = listed("", &Now::default(), &sessions);
        assert_eq!(headings(&groups), ["Sessions", "Actions"]);
        assert_eq!(
            titles(&groups[0]),
            ["repo-0", "repo-1", "repo-2", "repo-3", "repo-4"]
        );
    }

    #[test]
    fn with_no_sessions_it_shows_the_actions_and_pages() {
        let groups = listed("", &Now::default(), &[]);
        assert_eq!(headings(&groups), ["Actions", "Pages"]);
        assert_eq!(groups[1].rows.len(), Page::ALL.len());
    }

    #[test]
    fn only_spaces_count_as_nothing_typed() {
        assert_eq!(
            listed("  ", &Now::default(), &[]),
            listed("", &Now::default(), &[])
        );
    }

    #[test]
    fn the_group_with_the_best_row_comes_first() {
        let sessions = [session("notes-api", SessionState::Done)];
        let groups = listed("notes", &Now::default(), &sessions);
        assert_eq!(headings(&groups)[..2], ["Pages", "Sessions"]);
        let groups = listed("notes-api", &Now::default(), &sessions);
        assert_eq!(headings(&groups)[0], "Sessions");
    }

    #[test]
    fn letters_in_order_are_enough_and_case_doesnt_count() {
        let sessions = [session("Sync-Client", SessionState::Done)];
        let groups = listed("sycl", &Now::default(), &sessions);
        assert_eq!(titles(&groups[0]), ["Sync-Client"]);
    }

    #[test]
    fn equal_sessions_go_from_needs_you_to_done_then_newest_first() {
        let named = |id: &str, state| SessionSummary {
            session: SessionId(id.to_string()),
            ..session("api", state)
        };
        let sessions = [
            named("newest", SessionState::Done),
            named("running", SessionState::Running),
            named("asks", SessionState::NeedsYou),
            named("oldest", SessionState::Done),
        ];
        let groups = listed("api", &Now::default(), &sessions);
        let order: Vec<Pick> = groups[0].rows.iter().map(|row| row.pick.clone()).collect();
        let expected = ["asks", "running", "newest", "oldest"];
        assert_eq!(
            order,
            expected.map(|id| Pick::Session(SessionId(id.to_string())))
        );
    }

    #[test]
    fn a_group_shows_at_most_five_rows() {
        let sessions: Vec<SessionSummary> = (0..8)
            .map(|index| session(&format!("api-{index}"), SessionState::Done))
            .collect();
        let groups = listed("api", &Now::default(), &sessions);
        assert_eq!(groups[0].rows.len(), ROWS_PER_GROUP);
    }

    #[test]
    fn an_action_matches_on_its_keywords_and_shows_once() {
        let groups = listed("theme", &Now::default(), &[]);
        assert_eq!(
            titles(&groups[0]),
            [
                "Appearance: Same as macOS",
                "Appearance: Light",
                "Appearance: Dark"
            ]
        );
    }

    #[test]
    fn an_action_that_cant_run_now_isnt_found() {
        assert!(listed("add a folder", &Now::default(), &[]).is_empty());
        let now = Now {
            session_open: true,
            arm_running: false,
            modes: vec![PermissionMode::Ask],
        };
        let groups = listed("add a folder", &now, &[]);
        assert_eq!(titles(&groups[0]), ["Add a folder"]);
    }

    #[test]
    fn a_session_row_shows_its_state_and_a_badge_per_folder() {
        let mut summary = session("api", SessionState::Running);
        summary
            .folders
            .push(PathBuf::from("/Users/example/code/web"));
        let groups = listed("api", &Now::default(), &[summary]);
        let row = &groups[0].rows[0];
        assert_eq!(row.title, "api, web");
        assert_eq!(row.detail.as_deref(), Some("Running"));
        assert_eq!(row.badges.len(), 2);
    }

    fn repo(id: &str, folders: &[&str]) -> ListedRepo {
        ListedRepo {
            repo: RepoId(id.to_string()),
            folders: folders.iter().map(PathBuf::from).collect(),
        }
    }

    fn with_repos(query: &str, linked: bool, sessions: &[SessionSummary]) -> Vec<Group> {
        let repos = [
            repo(
                "github.com/acme/api",
                &["/Users/example/code/api", "/Users/example/old/api"],
            ),
            repo("github.com/acme/sync-service", &["/srv/sync"]),
        ];
        let lists = Lists {
            now: &Now::default(),
            sessions,
            asking: &BTreeMap::new(),
            repos: &repos,
            home: Some(Path::new("/Users/example")),
            linked,
        };
        groups(query, &lists)
    }

    #[test]
    fn a_repo_has_one_row_per_folder() {
        let groups = with_repos("api", true, &[]);
        assert_eq!(groups[0].heading, "Repos");
        assert_eq!(titles(&groups[0]), ["api", "api"]);
        let details: Vec<Option<&str>> = groups[0]
            .rows
            .iter()
            .map(|row| row.detail.as_deref())
            .collect();
        assert_eq!(details, [Some("~/code/api"), Some("~/old/api")]);
    }

    #[test]
    fn a_repo_matches_on_its_repo_id() {
        let groups = with_repos("acme/sync-service", true, &[]);
        assert_eq!(titles(&groups[0]), ["sync"]);
        assert_eq!(groups[0].rows[0].detail.as_deref(), Some("/srv/sync"));
    }

    #[test]
    fn nothing_typed_shows_no_repos() {
        let groups = with_repos("", true, &[]);
        assert!(!headings(&groups).contains(&"Repos"));
    }

    #[test]
    fn repos_wait_for_takod_under_the_rows_that_can_run() {
        let sessions = [session("sync-client", SessionState::Done)];
        let groups = with_repos("sync", false, &sessions);
        assert_eq!(headings(&groups), ["Sessions", "Repos"]);
        let row = &groups[1].rows[0];
        assert!(row.waits);
        assert_eq!(row.detail.as_deref(), Some("Waiting for takod…"));
    }
}
