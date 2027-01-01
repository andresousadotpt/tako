use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gpui::SharedString;
use gpui_kit_assets::IconName;
use tako_protocol::file::{FileFindResult, FoundFile};
use tako_protocol::language_server::TextPlace;
use tako_protocol::note::NoteId;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::storage::{ListedRepo, RepoId};
use tako_protocol::types::{SessionId, SessionState, SessionSummary};
use tako_search::rank;

use crate::connection::ServerKey;
use crate::labels;
use crate::labels::pull_request_story;
use crate::labels::scratch::{
    JUST_ASK, NO_FOLDER, SCRATCH_FOLDER, THE_SCRATCH_FOLDER, THE_SCRATCH_FOLDER_AT_THE_START,
};
use crate::pages::Page;
use crate::palette::areas::{self, PickedArea};
use crate::palette::files::ShownFiles;
use crate::palette::loop_rows::{self, LoopPick};
use crate::palette::loops::{LoopOfTask, ShownLoops, with_the_name};
use crate::palette::notes::{self, ShownNotes};
use crate::palette::registry::{self, Now, PaletteAction};
use crate::palette::symbol_rows::{self, PickedSymbol};
use crate::palette::symbol_search::ShownSymbols;
use crate::palette::text_rows::{self, TextLine};
use crate::palette::text_search::ShownText;
use crate::sessions;
use crate::settings_page::{self, sections::Section};

pub const ROWS_PER_GROUP: usize = 5;
const SHORTEST_SHARED_WORD: usize = 4;

pub type NameOf<'a> = &'a dyn Fn(&Path) -> String;

pub struct Lists<'a> {
    pub now: &'a Now,
    pub sessions: &'a [SessionSummary],
    pub asking: &'a BTreeMap<SessionId, String>,
    pub repos: &'a [ListedRepo],
    pub home: Option<&'a Path>,
    pub linked: bool,
    pub folder: Option<&'a Path>,
    pub loops: &'a ShownLoops,
    pub files: &'a ShownFiles,
    pub symbols: &'a ShownSymbols,
    pub text: &'a ShownText,
    pub notes: &'a ShownNotes,
    pub areas: &'a [PickedArea],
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTask {
    pub prompt: String,
    pub folder: Option<PathBuf>,
    pub runs: LoopOfTask,
}

impl NewTask {
    pub fn prompt_with_its_loop(&self) -> String {
        match &self.runs {
            LoopOfTask::ByDefault(_) => self.prompt.clone(),
            LoopOfTask::Named(name) => with_the_name(name, &self.prompt),
        }
    }

    pub fn in_words(&self) -> String {
        if self.prompt.is_empty() {
            self.prompt_with_its_loop().trim().to_string()
        } else {
            self.prompt.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedFile {
    pub session: SessionId,
    pub path: PathBuf,
    pub at: Option<TextPlace>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    NewSession(NewTask),
    Urgent(NewTask),
    Loop(LoopPick),
    Action(ListedAction),
    Page(Page),
    Settings(Section),
    Session(SessionId),
    Repo(PathBuf),
    NoFolder,
    Folder(PathBuf),
    File(PickedFile),
    Symbol(PickedSymbol),
    Text(TextLine),
    Note(NoteId),
    Area(PickedArea),
    PullRequest(PullRequestLink),
    FilesLater,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    Nothing,
    Icon(IconName),
    Session(SessionState),
    Repo(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub pick: Pick,
    pub mark: Mark,
    pub title: String,
    pub detail: Option<String>,
    pub badges: Vec<String>,
    pub waits: bool,
    pub card: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Info(String),
    Detail(String),
    Error(String),
    ErrorToTryAgain { error: String, again: Again },
    StoppedServer { detail: String, server: ServerKey },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Again {
    Text,
    Symbols,
    Server(ServerKey),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub heading: SharedString,
    pub count: Option<String>,
    pub more: Option<&'static str>,
    pub rows: Vec<Row>,
    pub notes: Vec<Note>,
}

impl Row {
    pub fn is_a_file_called(&self, name: &str) -> bool {
        let is_the_name = |path: &Path| path.as_os_str().eq_ignore_ascii_case(name);
        let path = Path::new(&self.title);
        matches!(self.pick, Pick::File(_))
            && (is_the_name(path) || path.file_name().map(Path::new).is_some_and(is_the_name))
    }
}

impl Group {
    pub fn with_heading(heading: impl Into<SharedString>) -> Group {
        Group {
            heading: heading.into(),
            count: None,
            more: None,
            rows: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn of_rows(heading: impl Into<SharedString>, rows: Vec<Row>) -> Group {
        Group {
            rows,
            ..Group::with_heading(heading)
        }
    }

    fn waits(&self) -> bool {
        self.rows.iter().all(|row| row.waits)
    }
}

pub struct Candidate {
    pub names: Vec<String>,
    pub row: Row,
}

impl Candidate {
    fn has_every_word(&self, query: &str) -> bool {
        self.names.iter().any(|name| has_every_word(name, query))
    }
}

pub fn has_every_word(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| name.contains(word))
}

struct Matched {
    group: Group,
    score: u32,
}

pub fn groups(query: &str, lists: &Lists) -> Vec<Group> {
    if query.trim().is_empty() {
        return nothing_typed(lists);
    }
    if let Some(link) = PullRequestLink::parse(query) {
        return vec![Group {
            rows: vec![pull_request_row(link, lists.linked)],
            ..Group::with_heading("")
        }];
    }
    if let Some(groups) = loop_rows::groups(query, lists) {
        return groups;
    }
    let mut groups = matching(query, lists);
    groups.extend(notes::group(query, lists.notes));
    groups.extend(areas::group(query, lists.areas, lists.repos));
    groups.extend(files_group(lists));
    groups.extend(symbol_rows::first_symbols(lists.symbols));
    groups.extend(text_rows::first_lines(lists.text));
    groups
}

fn pull_request_row(link: PullRequestLink, linked: bool) -> Row {
    Row {
        mark: Mark::Repo(format!("{}/{}", link.host, link.project)),
        title: pull_request_story::read(&link),
        detail: Some(if linked {
            pull_request_story::in_a_new_session(&link)
        } else {
            labels::WAITING_FOR_TAKOD.to_string()
        }),
        badges: Vec::new(),
        waits: !linked,
        card: false,
        pick: Pick::PullRequest(link),
    }
}

pub fn folders(query: &str, task: &str, lists: &Lists) -> Group {
    let rows = folder_rows(query, lists.repos, lists.home);
    let no_match = Note::Info(labels::no_folder_matches(query.trim()));
    Group {
        notes: rows.is_empty().then_some(no_match).into_iter().collect(),
        rows,
        ..Group::with_heading(labels::folder_for(task))
    }
}

pub fn folder_rows(query: &str, repos: &[ListedRepo], home: Option<&Path>) -> Vec<Row> {
    let no_folder = Candidate {
        names: vec![NO_FOLDER.to_string()],
        row: no_folder_row(),
    };
    let known = each_folder(repos, |folder| folder_row(folder, home));
    let candidates: Vec<Candidate> = [no_folder].into_iter().chain(known).collect();
    if query.trim().is_empty() {
        candidates
            .into_iter()
            .map(|candidate| candidate.row)
            .collect()
    } else {
        ranked_rows(query, &candidates, candidates.len()).0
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
            registry::actions_to_list(lists.now)
                .filter(|action| action.when.is_now(lists.now))
                .map(|action| action_row(action, lists.now))
                .collect(),
        ),
        (labels::PAGES, pages),
    ]
    .into_iter()
    .map(|(heading, rows)| Group::of_rows(heading, rows))
    .filter(|group| !group.rows.is_empty())
    .collect()
}

pub fn names_only_a_blocked_action(query: &str, lists: &Lists) -> bool {
    let named: Vec<Row> = candidates(query, lists)
        .into_iter()
        .flat_map(|(_, candidates)| candidates)
        .filter(|candidate| candidate.has_every_word(query))
        .map(|candidate| candidate.row)
        .collect();
    let names_an_action = named.iter().any(|row| matches!(row.pick, Pick::Action(_)));
    names_an_action && named.iter().all(|row| row.waits)
}

fn candidates(query: &str, lists: &Lists) -> [(&'static str, Vec<Candidate>); 5] {
    [
        (labels::ACTIONS, action_candidates(query, lists)),
        (labels::PAGES, page_candidates()),
        (settings_page::labels::SETTINGS, settings_candidates()),
        (labels::SESSIONS, session_candidates(lists)),
        (labels::REPOS, repo_candidates(lists)),
    ]
}

fn matching(query: &str, lists: &Lists) -> Vec<Group> {
    let candidates = candidates(query, lists);
    let words = words(query);
    let one_word = query.split_whitespace().nth(1).is_none();
    let named = candidates
        .iter()
        .flat_map(|(_, candidates)| candidates)
        .any(|candidate| candidate.has_every_word(query));
    let is_a_task = !one_word && !named;
    let related = is_a_task
        .then(|| related(&words, lists))
        .filter(|group| !group.rows.is_empty());
    let found = ranked(query, candidates)
        .into_iter()
        .filter_map(|group| without(group, related.as_ref()));
    let mut groups: Vec<Group> = related.iter().cloned().chain(found).collect();
    let first = lists.linked && (is_a_task || groups.is_empty());
    let runs = lists.loops.by_default();
    let new_session = loop_rows::new_session(query.trim(), runs, first, lists);
    let place = if first { 0 } else { groups.len() };
    groups.insert(place, new_session);
    groups
}

fn ranked(query: &str, candidates: [(&'static str, Vec<Candidate>); 5]) -> Vec<Group> {
    let mut matched: Vec<Matched> = candidates
        .into_iter()
        .filter_map(|(heading, candidates)| best(query, heading, candidates))
        .collect();
    matched.sort_by_key(|matched| (matched.group.waits(), std::cmp::Reverse(matched.score)));
    matched.into_iter().map(|matched| matched.group).collect()
}

fn without(group: Group, shown: Option<&Group>) -> Option<Group> {
    let is_shown = |row: &Row| {
        shown.is_some_and(|shown| shown.rows.iter().any(|other| other.pick == row.pick))
    };
    let rows: Vec<Row> = group
        .rows
        .into_iter()
        .filter(|row| !is_shown(row))
        .collect();
    (!rows.is_empty()).then(|| Group::of_rows(group.heading, rows))
}

fn related(words: &BTreeSet<String>, lists: &Lists) -> Group {
    let rows = by_urgency(lists)
        .into_iter()
        .filter(|summary| {
            self::words(&sessions::names_to_search(summary).join(" "))
                .iter()
                .any(|word| word.chars().count() >= SHORTEST_SHARED_WORD && words.contains(word))
        })
        .take(ROWS_PER_GROUP)
        .map(|summary| session_row(summary, lists))
        .collect();
    Group::of_rows(labels::RELATED, rows)
}

fn words(text: &str) -> BTreeSet<String> {
    text.split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub fn new_session_row(prompt: &str, runs: LoopOfTask, card: bool, lists: &Lists) -> Row {
    let folder = lists.folder.filter(|_| lists.linked);
    let detail = match folder {
        _ if !lists.linked => labels::WAITING_FOR_TAKOD.to_string(),
        Some(folder) => labels::in_folder(&sessions::folder_name(folder)),
        None => NO_FOLDER.to_string(),
    };
    let task = NewTask {
        prompt: prompt.to_string(),
        folder: lists.folder.map(Path::to_path_buf),
        runs,
    };
    Row {
        title: labels::new_session_with(&task.in_words()),
        pick: Pick::NewSession(task),
        mark: Mark::Icon(IconName::Plus),
        detail: Some(detail),
        badges: folder
            .iter()
            .map(|folder| folder.display().to_string())
            .collect(),
        waits: !lists.linked,
        card,
    }
}

fn best(query: &str, heading: &'static str, candidates: Vec<Candidate>) -> Option<Matched> {
    let (waiting, that_run): (Vec<Candidate>, Vec<Candidate>) = candidates
        .into_iter()
        .partition(|candidate| candidate.row.waits);
    let (mut rows, score) = ranked_rows(query, &that_run, ROWS_PER_GROUP);
    let (rows_that_wait, waiting_score) = ranked_rows(query, &waiting, ROWS_PER_GROUP);
    rows.extend(rows_that_wait);
    rows.truncate(ROWS_PER_GROUP);
    Some(Matched {
        group: Group::of_rows(heading, rows),
        score: score.or(waiting_score)?,
    })
}

pub fn ranked_rows(query: &str, candidates: &[Candidate], limit: usize) -> (Vec<Row>, Option<u32>) {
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
    let score = ranked.first().map(|found| found.score);
    let mut shown: Vec<usize> = Vec::new();
    for found in ranked {
        let owner = owners[found.index];
        if !shown.contains(&owner) {
            shown.push(owner);
        }
        if shown.len() == limit {
            break;
        }
    }
    let rows = shown
        .into_iter()
        .map(|owner| candidates[owner].row.clone())
        .collect();
    (rows, score)
}

fn action_candidates(query: &str, lists: &Lists) -> Vec<Candidate> {
    registry::actions_to_list(lists.now)
        .map(|action| Candidate {
            names: names_of(action, query),
            row: action_row(action, lists.now),
        })
        .filter(|candidate| !candidate.row.waits || candidate.has_every_word(query))
        .collect()
}

fn names_of(action: &PaletteAction, query: &str) -> Vec<String> {
    let names: Vec<&str> = std::iter::once(&action.name)
        .chain(action.keywords)
        .copied()
        .collect();
    let joined = names.join(" ");
    let spans_names =
        !names.iter().any(|name| has_every_word(name, query)) && has_every_word(&joined, query);
    names
        .into_iter()
        .map(str::to_string)
        .chain(spans_names.then_some(joined))
        .collect()
}

fn action_row(action: &'static PaletteAction, now: &Now) -> Row {
    let blocked = action.when.blocked(now);
    Row {
        pick: Pick::Action(ListedAction(action)),
        mark: Mark::Icon(action.icon),
        title: action.name.to_string(),
        waits: blocked.is_some(),
        detail: blocked,
        badges: Vec::new(),
        card: false,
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
        card: false,
    }
}

fn settings_candidates() -> Vec<Candidate> {
    Section::built()
        .map(|section| {
            let title = settings_page::labels::open_section(section.label());
            let its_rows = settings_page::rows::names_in(section);
            Candidate {
                names: [title.clone()].into_iter().chain(its_rows).collect(),
                row: Row {
                    pick: Pick::Settings(section),
                    mark: Mark::Nothing,
                    title,
                    detail: None,
                    badges: Vec::new(),
                    waits: false,
                    card: false,
                },
            }
        })
        .collect()
}

fn session_candidates(lists: &Lists) -> Vec<Candidate> {
    by_urgency(lists)
        .into_iter()
        .map(|summary| Candidate {
            names: sessions::names_to_search(summary),
            row: session_row(summary, lists),
        })
        .collect()
}

fn by_urgency<'a>(lists: &Lists<'a>) -> Vec<&'a SessionSummary> {
    let mut sessions: Vec<&SessionSummary> = lists.sessions.iter().collect();
    sessions.sort_by_key(|summary| urgency(summary.state));
    sessions
}

fn repo_candidates(lists: &Lists) -> Vec<Candidate> {
    each_folder(lists.repos, |folder| repo_row(folder, lists))
}

fn each_folder(repos: &[ListedRepo], row: impl Fn(&Path) -> Row) -> Vec<Candidate> {
    repos
        .iter()
        .flat_map(|repo| repo.folders.iter().map(move |folder| (repo, folder)))
        .map(|(repo, folder)| Candidate {
            names: vec![sessions::folder_name(folder), repo.repo.0.clone()],
            row: row(folder),
        })
        .collect()
}

fn repo_row(folder: &Path, lists: &Lists) -> Row {
    let row = Row {
        pick: Pick::Repo(folder.to_path_buf()),
        ..folder_row(folder, lists.home)
    };
    if lists.linked {
        row
    } else {
        Row {
            detail: Some(labels::WAITING_FOR_TAKOD.to_string()),
            waits: true,
            ..row
        }
    }
}

fn no_folder_row() -> Row {
    Row {
        pick: Pick::NoFolder,
        mark: Mark::Nothing,
        title: NO_FOLDER.to_string(),
        detail: Some(JUST_ASK.to_string()),
        badges: Vec::new(),
        waits: false,
        card: false,
    }
}

fn folder_row(folder: &Path, home: Option<&Path>) -> Row {
    Row {
        pick: Pick::Folder(folder.to_path_buf()),
        mark: Mark::Icon(IconName::GitBranch),
        title: sessions::folder_name(folder),
        detail: Some(labels::home_path(folder, home)),
        badges: vec![folder.display().to_string()],
        waits: false,
        card: false,
    }
}

fn files_group(lists: &Lists) -> Option<Group> {
    let (rows, notes) = match lists.files {
        ShownFiles::Nothing => return None,
        ShownFiles::WaitForTakod { folders } => (vec![files_later_row(folders, lists)], Vec::new()),
        ShownFiles::Finding => (
            Vec::new(),
            vec![Note::Info(labels::FINDING_FILES.to_string())],
        ),
        ShownFiles::Failed(error) => (
            Vec::new(),
            vec![Note::Error(labels::cant_search_files(error))],
        ),
        ShownFiles::Found { session, found } => (
            found
                .files
                .iter()
                .map(|file| file_row(session, file, lists))
                .collect(),
            folder_notes(found, lists),
        ),
    };
    let has_something = !rows.is_empty() || !notes.is_empty();
    has_something.then(|| Group {
        rows,
        notes,
        ..Group::with_heading(labels::FILES)
    })
}

fn is_scratch(folder: &Path, lists: &Lists) -> bool {
    let mut sessions = lists.sessions.iter();
    sessions.any(|summary| summary.scratch.as_deref() == Some(folder))
}

pub fn name_in_a_sentence(folder: &Path, lists: &Lists) -> String {
    if is_scratch(folder, lists) {
        THE_SCRATCH_FOLDER.to_string()
    } else {
        sessions::folder_name(folder)
    }
}

fn folder_notes(found: &FileFindResult, lists: &Lists) -> Vec<Note> {
    let unread = |folder| Note::Error(labels::cant_read(&labels::home_path(folder, lists.home)));
    let cut_short = |folder| {
        Note::Detail(if is_scratch(folder, lists) {
            labels::searches_only_some_files(THE_SCRATCH_FOLDER_AT_THE_START)
        } else {
            labels::searches_only_some_files(&sessions::folder_name(folder))
        })
    };
    let failed = found.failed.iter().map(PathBuf::as_path).map(unread);
    let large = found.cut_short.iter().map(PathBuf::as_path).map(cut_short);
    failed.chain(large).collect()
}

fn file_row(session: &SessionId, file: &FoundFile, lists: &Lists) -> Row {
    let badge = badge_of(file.repo.as_ref(), &file.folder);
    Row {
        pick: Pick::File(PickedFile {
            session: session.clone(),
            path: file.folder.join(&file.path),
            at: None,
        }),
        mark: Mark::Icon(IconName::Menu),
        title: on_one_line(&file.path),
        detail: Some(if is_scratch(&file.folder, lists) {
            SCRATCH_FOLDER.to_string()
        } else {
            sessions::folder_name(&file.folder)
        }),
        badges: vec![badge],
        waits: false,
        card: false,
    }
}

pub fn badge_of(repo: Option<&RepoId>, folder: &Path) -> String {
    match repo {
        Some(repo) => repo.0.clone(),
        None => folder.display().to_string(),
    }
}

pub fn on_one_line(path: &Path) -> String {
    path.to_string_lossy().replace(
        char::is_control,
        char::REPLACEMENT_CHARACTER.encode_utf8(&mut [0; 4]),
    )
}

fn files_later_row(folders: &[PathBuf], lists: &Lists) -> Row {
    let names: Vec<String> = folders
        .iter()
        .map(|folder| name_in_a_sentence(folder, lists))
        .collect();
    Row {
        pick: Pick::FilesLater,
        mark: Mark::Icon(IconName::Menu),
        title: labels::files_in(&names),
        detail: Some(labels::WAITING_FOR_TAKOD.to_string()),
        badges: Vec::new(),
        waits: true,
        card: false,
    }
}

pub fn only_new_session_matches(groups: &[Group]) -> bool {
    groups
        .iter()
        .flat_map(|group| &group.rows)
        .filter(|row| !comes_from_takod(&row.pick))
        .all(|row| matches!(row.pick, Pick::NewSession(_) | Pick::Urgent(_)))
}

fn comes_from_takod(pick: &Pick) -> bool {
    matches!(
        pick,
        Pick::File(_)
            | Pick::FilesLater
            | Pick::Symbol(_)
            | Pick::Text(_)
            | Pick::Note(_)
            | Pick::Area(_)
    )
}

pub fn file_your_text_names(query: &str, groups: &[Group]) -> Option<PickedFile> {
    let one_word = query.split_whitespace().nth(1).is_none();
    groups
        .iter()
        .flat_map(|group| &group.rows)
        .find_map(|row| match &row.pick {
            Pick::File(file) if one_word || has_every_word(&row.title, query) => Some(file.clone()),
            _ => None,
        })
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
        card: false,
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::agent::PermissionMode;
    use tako_protocol::storage::RepoId;
    use tako_protocol::types::{GivenTitle, SessionTitle, TitleFrom};

    use super::*;

    fn session(folder: &str, state: SessionState) -> SessionSummary {
        SessionSummary {
            session: SessionId(folder.to_string()),
            title: SessionTitle::default(),
            folders: vec![PathBuf::from(format!("/Users/example/code/{folder}"))],
            scratch: None,
            state,
            waits_for: None,
            pull_requests_ended: None,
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
            folder: None,
            loops: &ShownLoops::Reading,
            symbols: &ShownSymbols::Nothing,
            text: &ShownText::Nothing,
            notes: &ShownNotes::Nothing,
            areas: &[],
            files: &ShownFiles::Nothing,
        };
        groups(query, &lists)
    }

    fn headings(groups: &[Group]) -> Vec<&str> {
        groups.iter().map(|group| group.heading.as_ref()).collect()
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

    fn in_a_session() -> Now {
        Now {
            linked: true,
            session_open: true,
            modes: vec![PermissionMode::Ask],
            why_no_mode: "Claude Code doesn't offer it".to_string(),
            ..Now::default()
        }
    }

    fn shown(group: &Group) -> Vec<(&str, Option<&str>, bool)> {
        group
            .rows
            .iter()
            .map(|row| (row.title.as_str(), row.detail.as_deref(), row.waits))
            .collect()
    }

    #[test]
    fn an_action_that_cant_run_now_is_gray_with_the_reason() {
        for (query, title, reason) in [
            (
                "stop all arms",
                "Stop all arms in this session",
                "No arm is running",
            ),
            (
                "read only",
                "Set mode: Read only",
                "Claude Code doesn't offer it",
            ),
        ] {
            let groups = listed(query, &in_a_session(), &[]);
            assert_eq!(headings(&groups), ["Actions", "New session"]);
            assert_eq!(shown(&groups[0]), [(title, Some(reason), true)]);
        }
    }

    #[test]
    fn a_gray_action_needs_every_word_you_typed() {
        let groups = listed("stop all the arms", &in_a_session(), &[]);
        assert_eq!(headings(&groups), ["New session"]);
        let groups = listed("stpallarms", &in_a_session(), &[]);
        assert_eq!(headings(&groups), ["New session"]);
    }

    #[test]
    fn a_gray_action_goes_under_the_ones_that_can_run() {
        let groups = listed("stop all", &in_a_session(), &[]);
        assert_eq!(
            shown(&groups[0]),
            [
                ("Stop all and quit", None, false),
                (
                    "Stop all arms in this session",
                    Some("No arm is running"),
                    true
                ),
            ]
        );
    }

    #[test]
    fn a_group_with_only_gray_actions_goes_under_the_ones_that_can_run() {
        let sessions = [session("stop all arms today", SessionState::Done)];
        let groups = listed("stop all arms", &in_a_session(), &sessions);
        assert_eq!(headings(&groups), ["Sessions", "Actions", "New session"]);
    }

    #[test]
    fn nothing_typed_lists_only_the_actions_that_can_run() {
        let working = Now {
            arm_works: true,
            ..in_a_session()
        };
        for now in [Now::default(), working] {
            let groups = listed("", &now, &[]);
            assert!(groups[0].rows.iter().all(|row| !row.waits));
        }
    }

    #[test]
    fn a_blocked_action_counts_only_when_no_other_row_has_your_words() {
        let working = Now {
            arm_running: true,
            arm_works: true,
            ..in_a_session()
        };
        let idle = Now {
            arm_works: false,
            ..working.clone()
        };
        let old_logs = [session("delete old logs", SessionState::Done)];
        let only_blocked = |query, now, sessions| {
            let lists = Lists {
                now,
                sessions,
                asking: &BTreeMap::new(),
                repos: &[],
                home: None,
                linked: true,
                folder: None,
                loops: &ShownLoops::Reading,
                symbols: &ShownSymbols::Nothing,
                text: &ShownText::Nothing,
                notes: &ShownNotes::Nothing,
                areas: &[],
                files: &ShownFiles::Nothing,
            };
            names_only_a_blocked_action(query, &lists)
        };
        assert!(only_blocked("delete session", &working, &old_logs));
        assert!(only_blocked("delete", &working, &[]));
        assert!(!only_blocked("delete", &working, &old_logs));
        assert!(!only_blocked("delete session", &idle, &[]));
        assert!(!only_blocked("delete the old login page", &working, &[]));
        assert!(!only_blocked("", &working, &[]));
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

    fn two_repos() -> [ListedRepo; 2] {
        [
            repo(
                "github.com/acme/api",
                &["/Users/example/code/api", "/Users/example/old/api"],
            ),
            repo("github.com/acme/sync-service", &["/srv/sync"]),
        ]
    }

    fn with_repos(query: &str, linked: bool, sessions: &[SessionSummary]) -> Vec<Group> {
        let repos = two_repos();
        let lists = Lists {
            now: &Now::default(),
            sessions,
            asking: &BTreeMap::new(),
            repos: &repos,
            home: Some(Path::new("/Users/example")),
            linked,
            folder: Some(Path::new("/Users/example/code/api")),
            loops: &ShownLoops::Reading,
            symbols: &ShownSymbols::Nothing,
            text: &ShownText::Nothing,
            notes: &ShownNotes::Nothing,
            areas: &[],
            files: &ShownFiles::Nothing,
        };
        groups(query, &lists)
    }

    #[test]
    fn a_repo_has_one_row_per_folder() {
        let groups = with_repos("api", true, &[]);
        assert_eq!(groups[0].heading.as_ref(), "Repos");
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

    fn folders_of(query: &str, repos: &[ListedRepo], linked: bool) -> Group {
        let lists = Lists {
            now: &Now::default(),
            sessions: &[],
            asking: &BTreeMap::new(),
            repos,
            home: Some(Path::new("/Users/example")),
            linked,
            folder: None,
            loops: &ShownLoops::Reading,
            symbols: &ShownSymbols::Nothing,
            text: &ShownText::Nothing,
            notes: &ShownNotes::Nothing,
            areas: &[],
            files: &ShownFiles::Nothing,
        };
        folders(query, TASK, &lists)
    }

    fn details(group: &Group) -> Vec<&str> {
        group
            .rows
            .iter()
            .filter_map(|row| row.detail.as_deref())
            .collect()
    }

    #[test]
    fn the_folder_list_shows_every_folder_under_your_text() {
        let group = folders_of("", &two_repos(), true);
        assert_eq!(group.heading.as_ref(), format!("Folder for “{TASK}”"));
        let every = ["Just ask or learn", "~/code/api", "~/old/api", "/srv/sync"];
        assert_eq!(details(&group), every);
        assert_eq!(group.rows[0].title, "No folder");
        assert_eq!(group.rows[0].pick, Pick::NoFolder);
    }

    #[test]
    fn the_folder_list_isnt_cut_at_five_rows() {
        let folders: Vec<String> = (0..8).map(|index| format!("/srv/api-{index}")).collect();
        let folders: Vec<&str> = folders.iter().map(String::as_str).collect();
        let repos = [repo("github.com/acme/api", &folders)];
        assert_eq!(folders_of("", &repos, true).rows.len(), 9);
        assert_eq!(folders_of("api", &repos, true).rows.len(), 8);
    }

    #[test]
    fn the_folder_list_filters_on_the_name_and_the_repo_id() {
        let repos = two_repos();
        assert_eq!(titles(&folders_of("syn", &repos, true)), ["sync"]);
        assert_eq!(titles(&folders_of("acme/sync", &repos, true)), ["sync"]);
        assert_eq!(titles(&folders_of("no fo", &repos, true)), ["No folder"]);
        assert!(folders_of("mobile", &repos, true).rows.is_empty());
    }

    #[test]
    fn you_can_pick_a_folder_while_takod_is_down() {
        let group = folders_of("", &two_repos(), false);
        assert!(group.rows.iter().all(|row| !row.waits));
    }

    #[test]
    fn repos_wait_for_takod_under_the_rows_that_can_run() {
        let sessions = [session("sync-client", SessionState::Done)];
        let groups = with_repos("sync", false, &sessions);
        assert_eq!(headings(&groups), ["Sessions", "Repos", "New session"]);
        let row = &groups[1].rows[0];
        assert!(row.waits);
        assert_eq!(row.detail.as_deref(), Some("Waiting for takod…"));
    }

    const TASK: &str = "login sometimes fails on the first try";

    #[test]
    fn a_pull_request_waits_for_takod() {
        let link = "https://gitlab.com/acme/api/-/merge_requests/7/diffs?tab=1";
        let row_of = |linked| {
            let mut groups = with_repos(link, linked, &[]);
            assert_eq!(headings(&groups), [""]);
            groups.remove(0).rows.remove(0)
        };
        assert_eq!(row_of(true).title, "Read pull request #7");
        assert!(!row_of(true).waits);
        assert!(row_of(false).waits);
        assert_eq!(row_of(false).detail.as_deref(), Some("Waiting for takod…"));
    }

    #[test]
    fn one_word_puts_new_session_last() {
        let groups = with_repos("bots", true, &[]);
        assert_eq!(headings(&groups), ["Pages", "New session"]);
        let row = &groups[1].rows[0];
        assert_eq!(row.title, "New session: “bots”");
        assert_eq!(row.detail.as_deref(), Some("in api"));
        assert!(!row.card);
    }

    #[test]
    fn a_row_with_every_word_puts_new_session_last() {
        let groups = with_repos("notes go", true, &[]);
        assert_eq!(headings(&groups).last(), Some(&"New session"));
        let groups = with_repos("dark theme", true, &[]);
        assert_eq!(titles(&groups[0])[0], "Appearance: Dark");
        assert_eq!(headings(&groups).last(), Some(&"New session"));
    }

    #[test]
    fn a_task_puts_new_session_first() {
        let groups = with_repos(TASK, true, &[]);
        assert_eq!(headings(&groups), ["New session"]);
        let row = &groups[0].rows[0];
        assert!(row.card);
        assert_eq!(
            row.pick,
            Pick::NewSession(NewTask {
                prompt: TASK.to_string(),
                folder: Some(PathBuf::from("/Users/example/code/api")),
                runs: LoopOfTask::ByDefault(None),
            })
        );
    }

    #[test]
    fn with_no_match_one_word_still_starts_a_session() {
        let groups = with_repos("zzzz", true, &[]);
        assert_eq!(headings(&groups), ["New session"]);
        assert!(groups[0].rows[0].card);
    }

    #[test]
    fn with_no_session_a_task_starts_with_no_folder() {
        let groups = listed(TASK, &Now::default(), &[]);
        let row = &groups[0].rows[0];
        assert_eq!(row.detail.as_deref(), Some("No folder"));
        assert!(row.badges.is_empty());
    }

    fn asked(session_id: &str, prompt: &str) -> SessionSummary {
        SessionSummary {
            session: SessionId(session_id.to_string()),
            title: SessionTitle {
                yours: None,
                given: Some(GivenTitle {
                    text: prompt.to_string(),
                    from: TitleFrom::Prompt,
                }),
            },
            ..session("api", SessionState::Done)
        }
    }

    #[test]
    fn a_session_is_found_by_its_title_and_by_its_folder() {
        let sessions = [asked("api", "Add retry"), asked("api-2", "Rename users")];
        let found = |query: &str| -> Vec<String> {
            listed(query, &Now::default(), &sessions)
                .into_iter()
                .filter(|group| group.heading.as_ref() == labels::SESSIONS)
                .flat_map(|group| group.rows)
                .map(|row| row.title)
                .collect()
        };
        assert_eq!(found("retry"), ["Add retry"]);
        assert_eq!(found("api"), ["Add retry", "Rename users"]);
    }

    #[test]
    fn related_sessions_share_a_word_of_four_letters() {
        let sessions = [
            session("api-login", SessionState::Done),
            session("the-first", SessionState::NeedsYou),
            session("try-on", SessionState::Done),
            session("log", SessionState::Done),
        ];
        let groups = with_repos(TASK, true, &sessions);
        assert_eq!(headings(&groups), ["New session", "Related"]);
        assert_eq!(titles(&groups[1]), ["the-first", "api-login"]);
    }

    #[test]
    fn new_session_waits_for_takod_at_the_end() {
        let sessions = [session("login", SessionState::Done)];
        let groups = with_repos(TASK, false, &sessions);
        assert_eq!(headings(&groups), ["Related", "New session"]);
        let row = &groups[1].rows[0];
        assert!(row.waits && !row.card && row.badges.is_empty());
        assert_eq!(row.detail.as_deref(), Some("Waiting for takod…"));
    }

    fn with_files(query: &str, files: &ShownFiles) -> Vec<Group> {
        let lists = Lists {
            loops: &ShownLoops::Reading,
            symbols: &ShownSymbols::Nothing,
            text: &ShownText::Nothing,
            notes: &ShownNotes::Nothing,
            areas: &[],
            now: &Now::default(),
            sessions: &[],
            asking: &BTreeMap::new(),
            repos: &[],
            home: Some(Path::new("/Users/example")),
            linked: true,
            folder: None,
            files,
        };
        groups(query, &lists)
    }

    fn found(paths: &[&str], failed: &[&str]) -> ShownFiles {
        let files = paths.iter().map(|path| FoundFile {
            folder: PathBuf::from("/Users/example/code/web"),
            path: PathBuf::from(path),
            repo: None,
        });
        ShownFiles::Found {
            session: SessionId("web".to_string()),
            found: FileFindResult {
                files: files.collect(),
                failed: failed.iter().map(PathBuf::from).collect(),
                cut_short: Vec::new(),
            },
        }
    }

    fn found_with_cut_short(paths: &[&str], failed: &[&str], cut_short: &[&str]) -> ShownFiles {
        let ShownFiles::Found { session, found } = found(paths, failed) else {
            unreachable!("found gives files");
        };
        let cut_short = cut_short.iter().map(PathBuf::from).collect();
        ShownFiles::Found {
            session,
            found: FileFindResult { cut_short, ..found },
        }
    }

    #[test]
    fn a_file_row_shows_its_path_and_its_folder() {
        let groups = with_files("app", &found(&["src/App.tsx"], &[]));
        let files = groups.last().unwrap();
        assert_eq!(files.heading.as_ref(), "Files");
        assert_eq!(shown(files), [("src/App.tsx", Some("web"), false)]);
        assert_eq!(files.rows[0].badges, ["/Users/example/code/web"]);
        assert_eq!(
            files.rows[0].pick,
            Pick::File(PickedFile {
                session: SessionId("web".to_string()),
                path: PathBuf::from("/Users/example/code/web/src/App.tsx"),
                at: None,
            })
        );
    }

    #[test]
    fn files_dont_move_the_groups_above_them() {
        for query in ["bots", "zzzz", TASK] {
            let before = with_files(query, &ShownFiles::Nothing);
            let mut after = with_files(query, &found(&["src/bots.ts"], &[]));
            assert_eq!(after.pop().unwrap().heading.as_ref(), "Files");
            assert_eq!(after, before);
        }
    }

    #[test]
    fn a_file_name_stays_on_one_line() {
        let groups = with_files("app", &found(&["a\nb\u{1b}.ts"], &[]));
        assert_eq!(titles(groups.last().unwrap()), ["a\u{fffd}b\u{fffd}.ts"]);
    }

    #[test]
    fn the_files_group_says_what_it_waits_for_or_what_failed() {
        let waiting = ShownFiles::WaitForTakod {
            folders: vec![
                PathBuf::from("/Users/example/code/sync-service"),
                PathBuf::from("/Users/example/code/web"),
            ],
        };
        let groups = with_files("app", &waiting);
        assert_eq!(
            shown(groups.last().unwrap()),
            [(
                "Files in sync-service and web",
                Some("Waiting for takod…"),
                true
            )]
        );
        let notes = |files| with_files("app", files).pop().unwrap().notes;
        let info = Note::Info("Finding files…".to_string());
        assert_eq!(notes(&ShownFiles::Finding), [info]);
        let error = Note::Error("tako can't read ~/code/web".to_string());
        assert_eq!(notes(&found(&[], &["/Users/example/code/web"])), [error]);
    }

    #[test]
    fn each_folder_tako_searches_in_part_has_a_line_after_the_errors() {
        let home = |name: &str| format!("/Users/example/code/{name}");
        let (api, web, docs) = (home("api"), home("web"), home("docs"));
        let files = found_with_cut_short(&["src/app.ts"], &[&api], &[&web, &docs]);
        let group = with_files("app", &files).pop().unwrap();
        assert_eq!(group.rows.len(), 1);
        let part = |name| {
            let words = "has more than 500,000 files, so tako searches only some of them";
            Note::Detail(format!("{name} {words}"))
        };
        let error = Note::Error("tako can't read ~/code/api".to_string());
        assert_eq!(group.notes, [error, part("web"), part("docs")]);
    }

    #[test]
    fn with_no_file_and_no_error_there_is_no_files_group() {
        let groups = with_files("app", &found(&[], &[]));
        assert!(!headings(&groups).contains(&"Files"));
    }

    #[test]
    fn your_text_names_a_file_with_one_word_or_every_word() {
        let files = found(&["src/fixtures/login.ts"], &[]);
        let names = |query| file_your_text_names(query, &with_files(query, &files)).is_some();
        assert!(names("fxlgn"));
        assert!(names("fix login"));
        assert!(!names("fix logout"));
    }
}
