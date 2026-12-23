use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit_assets::IconName;
use tako_protocol::CallError;
use tako_protocol::file::{
    FileSearchTextParams, FileWithText, LineWithText, TextFound, TextSearchId, UnreadFolder,
};
use tako_protocol::language_server::TextPlace;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_search::text::{TextQuery, WrongPattern};

use crate::actions::SearchText;
use crate::editor::open_files::YourText;
use crate::labels::text_search::TEXT_SEARCH;
use crate::palette::registry::{PaletteAction, When};

pub const PALETTE_ACTIONS: &[PaletteAction] = &[PaletteAction {
    name: TEXT_SEARCH,
    keywords: &["find in files", "grep"],
    icon: IconName::Search,
    when: When::HasFilesToSearch,
    action: || Box::new(SearchText),
}];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    pub session: SessionId,
    pub query: TextQuery,
    pub most: usize,
}

impl Search {
    pub fn params(&self, skip: Vec<PathBuf>) -> FileSearchTextParams {
        FileSearchTextParams {
            session: self.session.clone(),
            query: self.query.text.clone(),
            skip,
            case: self.query.match_case,
            word: self.query.whole_word,
            pattern: self.query.is_pattern,
            limit: Some(self.most),
        }
    }

    fn for_nothing_in(session: SessionId) -> Search {
        Search {
            session,
            query: TextQuery::default(),
            most: 0,
        }
    }

    fn is_for_nothing(&self) -> bool {
        self.query.text.is_empty()
    }
}

pub type YourLines = HashMap<PathBuf, Vec<LineWithText>>;

pub struct Started {
    pub search: TextSearchId,
    pub yours: YourLines,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLines {
    pub session: SessionId,
    pub folder: PathBuf,
    pub path_in_folder: PathBuf,
    pub repo: Option<RepoId>,
    pub lines: Vec<LineWithText>,
    pub is_yours: bool,
}

impl FileLines {
    fn new(session: &SessionId, file: FileWithText, yours: &mut YourLines) -> FileLines {
        let is_yours = file.matches.is_empty();
        let lines = if is_yours {
            let path = file.folder.join(&file.path);
            yours.remove(&path).unwrap_or_default()
        } else {
            file.matches
        };
        FileLines {
            session: session.clone(),
            folder: file.folder,
            path_in_folder: file.path,
            repo: file.repo,
            lines,
            is_yours,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.folder.join(&self.path_in_folder)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundText {
    pub files: Vec<Rc<FileLines>>,
    pub lines: usize,
    pub searching: Vec<PathBuf>,
    pub failed: Vec<UnreadFolder>,
    pub is_cut_short: bool,
    pub is_done: bool,
}

impl FoundText {
    pub fn has_no_match(&self) -> bool {
        self.is_done && self.lines == 0 && self.failed.is_empty()
    }

    fn add(&mut self, found: TextFound, running: &mut Running) {
        for file in found.files {
            let mut file = FileLines::new(&running.search.session, file, &mut running.yours);
            let room = running.search.most - self.lines;
            if file.lines.len() > room {
                file.lines.truncate(room);
                self.is_cut_short = true;
            }
            if !file.lines.is_empty() {
                self.lines += file.lines.len();
                self.files.push(Rc::new(file));
            }
        }
        self.failed.extend(found.failed);
        self.searching = found.searching;
        self.is_cut_short |= found.cut_short;
        self.is_done = found.done;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ShownText {
    #[default]
    Nothing,
    NoSession,
    WaitForTakod,
    Searching(Vec<PathBuf>),
    Found(FoundText),
    WrongPattern(WrongPattern),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    New,
    More,
    None,
}

struct Running {
    id: TextSearchId,
    search: Search,
    yours: YourLines,
    has_told: bool,
    is_done: bool,
}

#[derive(Default)]
pub struct TextSearch {
    wanted: Option<Search>,
    asked: Option<Search>,
    running: Option<Running>,
    failed: Option<Search>,
    came_early: Vec<TextFound>,
    shown: ShownText,
}

impl TextSearch {
    pub fn shown(&self) -> &ShownText {
        &self.shown
    }

    pub fn show_instead(&mut self, shown: ShownText) {
        let can_run = shown != ShownText::WaitForTakod;
        self.running = self
            .running
            .take()
            .filter(|running| can_run && !running.is_done);
        self.wanted = None;
        self.failed = None;
        self.shown = shown;
    }

    pub fn want(&mut self, search: Search, folders: &[PathBuf]) {
        if self.wanted.as_ref() == Some(&search) {
            return;
        }
        self.wanted = Some(search);
        self.failed = None;
        if !matches!(self.shown, ShownText::Found(_)) {
            self.shown = ShownText::Searching(folders.to_vec());
        }
    }

    pub fn search_again(&mut self) {
        self.running = None;
        self.failed = None;
    }

    pub fn next_call(&mut self) -> Option<Search> {
        if self.asked.is_some() {
            return None;
        }
        self.asked = match &self.wanted {
            Some(wanted) if self.is_answered(wanted) => None,
            Some(wanted) => Some(wanted.clone()),
            None => self.that_stops_the_last_one(),
        };
        if self.asked.is_some() {
            self.running = None;
        }
        self.asked.clone()
    }

    fn is_answered(&self, wanted: &Search) -> bool {
        let runs = self.running.as_ref().map(|running| &running.search);
        runs == Some(wanted) || self.failed.as_ref() == Some(wanted)
    }

    pub fn that_stops_the_last_one(&self) -> Option<Search> {
        let running = self.running.as_ref().filter(|running| !running.is_done)?;
        Some(Search::for_nothing_in(running.search.session.clone()))
    }

    pub fn has_the_newest(&self) -> bool {
        let has_told = self
            .running
            .as_ref()
            .is_some_and(|one| one.has_told && self.wanted.as_ref() == Some(&one.search));
        self.wanted.is_none() || self.failed.is_some() || has_told
    }

    pub fn is_unfinished(&self) -> bool {
        let is_done = self.running.as_ref().is_some_and(|running| running.is_done);
        self.wanted.is_some() && self.failed.is_none() && !is_done
    }

    pub fn answer(&mut self, answer: Result<Started, CallError>) -> News {
        let came_early = std::mem::take(&mut self.came_early);
        let Some(search) = self.asked.take().filter(|asked| !asked.is_for_nothing()) else {
            return News::None;
        };
        match answer {
            Ok(started) => {
                self.running = Some(Running {
                    id: started.search,
                    search,
                    yours: started.yours,
                    has_told: false,
                    is_done: false,
                });
                came_early
                    .into_iter()
                    .map(|found| self.hear(found))
                    .fold(News::None, News::and_then)
            }
            Err(CallError::Closed) => News::None,
            Err(_) if self.wanted.as_ref() != Some(&search) => News::None,
            Err(error) => {
                self.failed = Some(search);
                self.shown = ShownText::Failed(error.to_string());
                News::New
            }
        }
    }

    pub fn hear(&mut self, found: TextFound) -> News {
        if self.asked.is_some() {
            self.came_early.push(found);
            return News::None;
        }
        let Some(running) = self.running.as_mut().filter(|one| one.id == found.search) else {
            return News::None;
        };
        running.is_done = found.done;
        if self.wanted.as_ref() != Some(&running.search) {
            return News::None;
        }
        let is_the_first = !std::mem::replace(&mut running.has_told, true);
        if let (ShownText::Found(shown), false) = (&mut self.shown, is_the_first) {
            shown.add(found, running);
            return News::More;
        }
        let mut shown = FoundText::default();
        shown.add(found, running);
        self.shown = ShownText::Found(shown);
        News::New
    }
}

impl News {
    fn and_then(self, next: News) -> News {
        match self {
            News::None => next,
            News::New | News::More => self,
        }
    }
}

pub fn lines_of_yours(texts: &[YourText], search: &Search, folders: &[PathBuf]) -> YourLines {
    let mut lines = YourLines::new();
    let Ok(pattern) = search.query.compile() else {
        return lines;
    };
    let mut finder = pattern.finder();
    for yours in texts {
        let text = yours.text.to_string();
        let found = finder.lines_in(text.as_bytes(), search.most + 1);
        let found: Vec<LineWithText> = found
            .unwrap_or_default()
            .into_iter()
            .map(|line| {
                let at = TextPlace {
                    line: line.line,
                    column: line.column,
                };
                LineWithText::new(at, line.text, line.spans)
            })
            .collect();
        for path in paths_in(folders, &yours.real_path) {
            lines.insert(path, found.clone());
        }
    }
    lines
}

fn paths_in(folders: &[PathBuf], real_path: &Path) -> Vec<PathBuf> {
    folders
        .iter()
        .filter_map(|folder| {
            let real_folder = folder.canonicalize().ok()?;
            Some(folder.join(real_path.strip_prefix(real_folder).ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests;
