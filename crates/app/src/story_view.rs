use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::env;
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, ElementId, Entity, EventEmitter,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Task, Window, canvas, div, px,
};
use gpui_component::diff::{
    Diff, DiffAnnotation, DiffFile, DiffHunkSeparator, DiffLinePosition, DiffSide, DiffState,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_app::worktrees::{CantList, Listing, OlderChanges};
use tako_protocol::arm::ArmId;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::blank::{Blank, lines_of_your_part};
use tako_protocol::diff::FileDiff;
use tako_protocol::learner::LearnerReadParams;
use tako_protocol::session::{ArmState, SessionInfo};
use tako_protocol::storage::RepoId;
use tako_protocol::story::DiffStory;
use tako_protocol::task::{DiffSide as ChangeSide, Pin, Task as TakoTask};
use tako_protocol::types::SessionId;
use tako_protocol::worktree::{GitFailedData, Watching};
use tako_protocol::{CallError, code};
use tako_terminal::visible;

use crate::blank_card::in_thread::is_in_the_lesson;
use crate::blank_card::{BlankCard, WhereToWrite, YourPart};
use crate::connection::Connection;
use crate::diff_colors::{Marks, color_of_your_line, id_at, line_color, word_colors};
use crate::editor::view::OpenInEditor;
use crate::folder_undo::{FolderUndo, an_arm_can_write, width_of_undo};
use crate::labels;
use crate::learning_session::steps::waits_for_your_part;
use crate::link_state::LinkState;
use crate::parts::button::NamedButton;
use crate::parts::file_header::{FileNote, GAP, file_header, width_with_no_pins};
use crate::parts::pin::{PinText, pin, pin_row, width_with_line_gone};
use crate::parts::pinned::pinned_to_the_left;
use crate::parts::row_under::{LaterRows, card_under};
use crate::parts::story_row::{ARROW_WIDTH, heading_row, side_effect_file_row, side_effect_row};
use crate::parts::story_why::why_row;
use crate::pins::{self, PinPlace, PlacedPin, WantedPin};
use crate::plain_folder::PlainFolders;
use crate::pull_requests::merge_order::MergeOrder;
use crate::pull_requests::merge_order::card::MergeOrderCard;
use crate::reading_time::{FileText, OnScreen, ReadingTime, ShowsFiles, count_while_drawn};
use crate::repo_card::RepoCard;
use crate::session_view::AskAnAgent;
use crate::story_body::{self, Body, BodyOf};
use crate::story_files::{self, ChangedRows, FileContent, LineKind, TextDiff};
use crate::story_list::{self, Entry, LineCounts, StoryFile, StoryList};
use crate::story_order::{Fold, Row, StoryOrder, Told};
use crate::unlisted_changes;

const YOUR_PART: &str = "your-part";
const GAP_AROUND_THE_CARD: f32 = 12.;
const LINES_AROUND_A_CHANGE: usize = 3;
const LESS_THAN_A_LINE: Pixels = px(1.);
const HEIGHT_OF_A_LINE: Pixels = px(20.);

pub struct StoryView {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    watched: Option<(SessionId, u64)>,
    seen: Seen,
    list: StoryList,
    story: ReadStory,
    opened: HashSet<SharedString>,
    order: StoryOrder,
    merge_order: Entity<MergeOrderCard>,
    contents: HashMap<SharedString, ReadContent>,
    reading: HashMap<SharedString, u64>,
    rows: ChangedRows,
    marks: Marks,
    pins: Pins,
    placed_part: Option<PlacedPart>,
    blank_card: Entity<BlankCard>,
    diff: Entity<DiffState>,
    top_row: Rc<RefCell<Option<TopRow>>>,
    rows_on_screen: Rc<RefCell<HashSet<SharedString>>>,
    reading_time: ReadingTime,
    width: Rc<Cell<Pixels>>,
    scrolling_to: Option<Reading>,
    wanted_file: Option<(PathBuf, String)>,
    listing: Option<Listing>,
    older: Option<OlderChanges>,
    output_scroll: ScrollHandle,
    ask_error: Option<(SharedString, String)>,
    changes_ask_error: Option<String>,
    folder_undo: FolderUndo,
    repo_card: RepoCard,
    _subscriptions: [Subscription; 2],
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Seen {
    plain_folders: PlainFolders,
    worktrees: Vec<(PathBuf, u64, Watching)>,
    working: Vec<ArmId>,
    is_open_in_a_cli: bool,
    an_arm_can_write: bool,
}

#[derive(Default)]
struct ReadStory {
    told: Option<DiffStory>,
    asked: Option<StoryVersion>,
    asking: Option<Task<()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StoryVersion {
    generation: u64,
    revision: u64,
}

impl StoryVersion {
    fn covers(self, other: StoryVersion) -> bool {
        self.generation == other.generation && self.revision >= other.revision
    }
}

#[derive(Default)]
struct Pins {
    wanted: Vec<WantedPin>,
    placed: Vec<PlacedPin>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlacedPart {
    file: SharedString,
    under: Option<DiffLinePosition>,
    only_line: Option<DiffLinePosition>,
    write_at: WhereToWrite,
}

struct ReadContent {
    revision: u64,
    content: FileContent,
}

struct TopRow {
    space_above: Pixels,
    row: SharedString,
}

#[derive(Clone)]
enum Reading {
    Start,
    Row(SharedString),
    Line(DiffLinePosition),
}

impl EventEmitter<AskAnAgent> for StoryView {}

impl EventEmitter<OpenInEditor> for StoryView {}

impl StoryView {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<StoryView>) -> StoryView {
        let blank_card = cx.new(|_| BlankCard::new(connection.clone()));
        let subscriptions = [
            cx.observe(&connection, |view, _, cx| view.sync(cx)),
            cx.subscribe(&blank_card, |_, _, file: &OpenInEditor, cx| {
                cx.emit(file.clone())
            }),
        ];
        let diff = cx.new(|cx| {
            DiffState::new([], cx)
                .with_inline_unit(None)
                .with_context_lines(Some(LINES_AROUND_A_CHANGE))
        });
        let merge_order = cx.new(|_| MergeOrderCard::new(connection.clone()));
        StoryView {
            connection,
            session: None,
            watched: None,
            seen: Seen::default(),
            list: StoryList::default(),
            story: ReadStory::default(),
            opened: HashSet::new(),
            order: StoryOrder::default(),
            merge_order,
            contents: HashMap::new(),
            reading: HashMap::new(),
            rows: ChangedRows::default(),
            marks: Marks::default(),
            pins: Pins::default(),
            placed_part: None,
            blank_card,
            diff,
            top_row: Rc::default(),
            rows_on_screen: Rc::default(),
            reading_time: ReadingTime::default(),
            width: Rc::default(),
            scrolling_to: None,
            wanted_file: None,
            listing: None,
            older: None,
            output_scroll: ScrollHandle::new(),
            ask_error: None,
            changes_ask_error: None,
            folder_undo: FolderUndo::default(),
            repo_card: RepoCard::default(),
            _subscriptions: subscriptions,
        }
    }

    pub fn connection(&self) -> &Entity<Connection> {
        &self.connection
    }

    pub fn repo_card(&self) -> &RepoCard {
        &self.repo_card
    }

    pub fn repo_card_mut(&mut self) -> &mut RepoCard {
        &mut self.repo_card
    }

    pub fn folder_undo(&self) -> &FolderUndo {
        &self.folder_undo
    }

    pub fn folder_undo_mut(&mut self) -> &mut FolderUndo {
        &mut self.folder_undo
    }

    pub fn session(&self) -> Option<&SessionId> {
        self.session.as_ref()
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<StoryView>) {
        self.session = session;
        self.wanted_file = None;
        self.listing = None;
        self.older = None;
        self.forget_the_undo();
        self.forget_the_repo_card();
        self.forget_files(cx);
        self.sync(cx);
        cx.notify();
    }

    fn forget_files(&mut self, cx: &mut Context<StoryView>) {
        self.contents.clear();
        self.reading.clear();
        self.seen = Seen::default();
        self.ask_error = None;
        self.changes_ask_error = None;
        self.output_scroll = ScrollHandle::new();
        self.list = StoryList::default();
        self.story = ReadStory::default();
        self.opened.clear();
        self.order = StoryOrder::default();
        self.show_merge_order(MergeOrder::default(), cx);
        self.show_files(Reading::Start, cx);
    }

    pub fn listing(&self) -> Option<&Listing> {
        self.listing.as_ref()
    }

    pub fn older_changes(&self) -> Option<&OlderChanges> {
        self.older.as_ref()
    }

    pub fn output_scroll(&self) -> &ScrollHandle {
        &self.output_scroll
    }

    fn cant_list(&self) -> Option<&CantList> {
        match (&self.listing, &self.older) {
            (Some(Listing::Failed(cant)), _) => Some(cant),
            (_, older) => older.as_ref().map(|older| &older.cant),
        }
    }

    fn is_loading_again(&self) -> bool {
        self.older.as_ref().is_some_and(|older| older.is_loading)
    }

    pub fn changes_ask_error(&self) -> Option<&str> {
        self.changes_ask_error.as_deref()
    }

    pub fn list(&self) -> &StoryList {
        &self.list
    }

    pub fn plain_folders(&self) -> &PlainFolders {
        &self.seen.plain_folders
    }

    pub fn has_no_changes(&self) -> bool {
        self.list.is_empty() && self.listing == Some(Listing::Listed)
    }

    pub fn scroll_to(
        &mut self,
        worktree: &Path,
        path: &str,
        line: Option<(DiffSide, usize)>,
        cx: &mut Context<StoryView>,
    ) {
        let key = story_list::key_of(worktree, path);
        if self.order.row_that_holds(&key).is_none() {
            return;
        }
        if !self.order.shows_lines_of(&key) {
            self.opened.insert(key.clone());
            self.change_order(cx);
        }
        let target = match line {
            Some((side, line)) => Reading::Line(DiffLinePosition::new(key, side, line)),
            None => match self.order.row_that_holds(&key) {
                Some(row) => Reading::Row(row.clone()),
                None => Reading::Start,
            },
        };
        self.go_to(target, cx);
    }

    pub fn scroll_to_pin(&mut self, pin: &Pin, arm: &ArmId, cx: &mut Context<StoryView>) {
        let Some(file) = self.list.file_in(&pin.repo, &pin.path, arm).cloned() else {
            return;
        };
        let placed = self.pins.placed.iter().find(|placed| {
            placed.file == file.key && placed.wanted.pin == *pin && placed.wanted.arm == *arm
        });
        let line = match placed.map(|placed| &placed.place) {
            Some(PinPlace::Line { line, .. }) => Some((line.side(), line.line())),
            Some(PinPlace::Header) => None,
            None => Some((story_files::view_side(pin.side), pin.line as usize)),
        };
        self.scroll_to(&file.worktree, &pin.path, line, cx);
    }

    fn open_or_close(&mut self, row: &SharedString, cx: &mut Context<StoryView>) {
        let Some(row) = self.order.row(row) else {
            return;
        };
        let files = row.files();
        if row.is_open() {
            let list = &self.list;
            self.opened
                .retain(|file| list.place(file).is_some() && !files.contains(file));
        } else {
            self.opened.extend(files.iter().cloned());
        }
        self.change_order(cx);
        cx.notify();
    }

    #[cfg(test)]
    pub fn rows(&self) -> impl Iterator<Item = &SharedString> {
        self.order.rows().map(|(key, _)| key)
    }

    #[cfg(test)]
    pub fn diff(&self) -> &Entity<DiffState> {
        &self.diff
    }

    #[cfg(test)]
    pub fn file_note(&self, worktree: &Path, path: &str) -> Option<FileNote> {
        let file = self.list.file(&story_list::key_of(worktree, path))?;
        self.note(file)
    }

    #[cfg(test)]
    pub fn body(&self, key: &str) -> Option<Body> {
        self.body_of(&key.to_string().into())
    }

    pub fn try_again(&mut self, key: &SharedString, cx: &mut Context<StoryView>) {
        let reading = self.reading_now(cx);
        self.contents.remove(key);
        self.forget_ask_error(key);
        self.show_files(reading, cx);
        cx.notify();
    }

    pub fn list_again(&mut self, cx: &mut Context<StoryView>) {
        let is_connected = self.connection.read(cx).state() == LinkState::Connected;
        if is_connected && self.cant_list().is_some() && !self.is_loading_again() {
            self.changes_ask_error = None;
            self.start_watching(cx);
            self.sync_listing(cx);
        }
    }

    pub fn ask_about_the_changes(&mut self, cx: &mut Context<StoryView>) {
        let (Some(session), Some(cant)) = (&self.session, self.cant_list()) else {
            return;
        };
        let ask = unlisted_changes::ask_about(cant, session.clone(), self.info(cx));
        cx.emit(ask);
    }

    pub fn ask_an_agent(&self, key: &SharedString, cx: &mut Context<StoryView>) {
        let (Some(entry), Some(session)) = (self.list.entry(key), &self.session) else {
            return;
        };
        let (message, output, at) = match (entry, self.content(key)) {
            (Entry::Gone(gone), _) => {
                (labels::gone(gone.is_plain), String::new(), Timestamp::now())
            }
            (Entry::File(_), Some(FileContent::Failed(failure))) => {
                (labels::DIFF_FAILED, failure.message.clone(), failure.at)
            }
            (Entry::File(_), _) => return,
        };
        cx.emit(AskAnAgent {
            source: source_of(entry, session),
            shown: ShownError {
                message: message.to_string(),
                output,
                at: labels::in_your_time(&at.to_string(), &TimeZone::system()),
            },
            folder: None,
        });
    }

    pub fn open_in_the_editor(&self, key: &SharedString, cx: &mut Context<StoryView>) {
        if let Some(file) = self.list.file(key) {
            cx.emit(OpenInEditor {
                path: file.worktree.join(&file.changed.path),
                at: None,
            });
        }
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<StoryView>,
    ) {
        self.set_changes_ask_error(error, cx);
        let error = error.and_then(|(source, error)| match source {
            ErrorSource::Worktree {
                session,
                worktree,
                path,
            } => {
                self.session.as_ref().filter(|shown| *shown == session)?;
                if path.is_none() {
                    self.show_repo_ask_error(worktree, error);
                }
                let key = match path {
                    Some(path) => story_list::key_of(worktree, path),
                    None => story_list::key_of_worktree(worktree),
                };
                Some((key, error.clone()))
            }
            ErrorSource::Arm { .. }
            | ErrorSource::File { .. }
            | ErrorSource::Terminal { .. }
            | ErrorSource::Push { .. }
            | ErrorSource::Changes { .. }
            | ErrorSource::PullRequest { .. }
            | ErrorSource::Index
            | ErrorSource::BusinessKnowledge { .. }
            | ErrorSource::Learner
            | ErrorSource::BrainMap { .. }
            | ErrorSource::RepoSettings
            | ErrorSource::Schedule { .. }
            | ErrorSource::Delete { .. } => None,
        });
        if error == self.ask_error {
            return;
        }
        let reading = self.reading_now(cx);
        self.ask_error = error;
        self.show_files(reading, cx);
        cx.notify();
    }

    fn set_changes_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<StoryView>,
    ) {
        let error = error.and_then(|(source, error)| match source {
            ErrorSource::Changes { session, .. } => {
                (Some(session) == self.session.as_ref()).then(|| error.clone())
            }
            _ => None,
        });
        if error != self.changes_ask_error {
            self.changes_ask_error = error;
            cx.notify();
        }
    }

    fn forget_ask_error(&mut self, key: &SharedString) {
        self.ask_error = self.ask_error.take().filter(|(about, _)| about != key);
    }

    fn sync(&mut self, cx: &mut Context<StoryView>) {
        self.watch(cx);
        self.sync_listing(cx);
        self.sync_pins(cx);
        self.place_your_part(cx);
        let Some(session) = &self.session else {
            return;
        };
        let live = self.connection.read(cx).live_sessions();
        if !live.worktrees_are_listed(session) {
            return;
        }
        let worktrees: Vec<_> = live.worktrees_and_plain_folders(session).collect();
        let arms = || {
            let live = live.session(session).into_iter();
            live.flat_map(|live| &live.info().arms)
        };
        let scratch = live
            .session(session)
            .and_then(|live| live.info().scratch.as_deref());
        let seen = Seen {
            plain_folders: PlainFolders::among(worktrees.iter().copied(), scratch),
            worktrees: worktrees
                .iter()
                .map(|worktree| {
                    (
                        worktree.worktree.clone(),
                        worktree.revision,
                        worktree.watching,
                    )
                })
                .collect(),
            working: arms()
                .filter(|arm| arm.in_turn)
                .map(|arm| arm.arm.clone())
                .collect(),
            is_open_in_a_cli: arms().any(|arm| arm.state == ArmState::Attached),
            an_arm_can_write: self.info(cx).is_some_and(an_arm_can_write),
        };
        if seen != self.seen {
            let list = StoryList::a_to_z(worktrees);
            self.seen = seen;
            self.change_list(list, cx);
            cx.notify();
        }
        self.sync_merge_order(cx);
        self.read_story(cx);
        self.go_to_the_wanted_file(cx);
    }

    pub fn go_to_file_once_listed(
        &mut self,
        worktree: PathBuf,
        path: String,
        cx: &mut Context<StoryView>,
    ) {
        self.wanted_file = Some((worktree, path));
        self.go_to_the_wanted_file(cx);
    }

    fn go_to_the_wanted_file(&mut self, cx: &mut Context<StoryView>) {
        let is_listed = |(worktree, path): &mut (PathBuf, String)| {
            let key = story_list::key_of(worktree, path);
            self.order.row_that_holds(&key).is_some()
        };
        if let Some((worktree, path)) = self.wanted_file.take_if(is_listed) {
            self.scroll_to(&worktree, &path, None, cx);
        }
    }

    fn sync_pins(&mut self, cx: &mut Context<StoryView>) {
        let task = self.info(cx).and_then(|info| info.task.as_ref());
        let wanted = task.map(pins::pins_of).unwrap_or_default();
        if wanted != self.pins.wanted {
            self.pins.wanted = wanted;
            self.place_pins();
            cx.notify();
        }
    }

    fn place_pins(&mut self) {
        let place = |wanted: &WantedPin| {
            let pin = &wanted.pin;
            let file = self.list.file_in(&pin.repo, &pin.path, &wanted.arm)?;
            let text = self.text(&file.key)?;
            Some(PlacedPin {
                wanted: wanted.clone(),
                file: file.key.clone(),
                place: pins::place(pin, &file.key, &text.hunks),
            })
        };
        self.pins.placed = self.pins.wanted.iter().filter_map(place).collect();
    }

    fn place_your_part(&mut self, cx: &mut Context<StoryView>) {
        let part = self.your_part(cx);
        let placed = part
            .as_ref()
            .and_then(|part| self.where_your_part_is(&part.blank));
        let write_at = placed.as_ref().map(|placed| placed.write_at.clone());
        let write_at = write_at.or_else(|| self.where_the_arm_left(&part.as_ref()?.blank, cx));
        let stays_in_the_thread = self.teaches_you(cx);
        let placed = placed.filter(|_| !stays_in_the_thread);
        let is_in_the_diff =
            !stays_in_the_thread && (placed.is_some() || self.waits_for_the_files(cx));
        self.blank_card
            .update(cx, |card, cx| card.show(part, write_at, is_in_the_diff, cx));
        if self.placed_part != placed {
            self.placed_part = placed;
            cx.notify();
        }
    }

    fn your_part(&self, cx: &App) -> Option<YourPart> {
        let session = self.session.clone()?;
        let task = self.info(cx)?.task.as_ref()?;
        let blank = if task.learning.is_some() {
            task.blank.as_ref().filter(|blank| is_in_the_lesson(blank))
        } else {
            TakoTask::open_blank(task)
        };
        Some(YourPart {
            session,
            task: task.task.clone(),
            blank: blank?.clone(),
            waits: waits_for_your_part(task),
        })
    }

    fn teaches_you(&self, cx: &App) -> bool {
        let task = self.info(cx).and_then(|info| info.task.as_ref());
        task.is_some_and(|task| task.learning.is_some())
    }

    fn where_your_part_is(&self, blank: &Blank) -> Option<PlacedPart> {
        let file = self.list.file_in(&blank.repo, &blank.path, &blank.by.arm)?;
        let lines = self.text(&file.key).and_then(|text| {
            let new_lines = story_files::patch_lines(&text.hunks)
                .filter_map(|line| Some((line.number_on(ChangeSide::New)?, line.text)));
            lines_of_your_part(blank, new_lines)
        });
        let position = |line: usize| {
            let side = story_files::view_side(ChangeSide::New);
            DiffLinePosition::new(file.key.clone(), side, line)
        };
        let first = lines.as_ref().map(|lines| *lines.start());
        let only_line = first.and_then(|first| blank.only_line_in(first));
        let write_at = only_line
            .or(first)
            .and_then(|line| u32::try_from(line).ok());
        Some(PlacedPart {
            file: file.key.clone(),
            under: lines.map(|lines| position(*lines.end())),
            only_line: only_line.map(position),
            write_at: WhereToWrite {
                path: file.worktree.join(&blank.path),
                line: write_at.unwrap_or_else(|| blank.only_line.unwrap_or(blank.line)),
            },
        })
    }

    fn where_the_arm_left(&self, blank: &Blank, cx: &App) -> Option<WhereToWrite> {
        let info = self.info(cx)?;
        let arm = info.arms.iter().find(|arm| arm.arm == blank.by.arm)?;
        let folder = arm.work_folder().or_else(|| info.folder_of(&blank.repo))?;
        Some(WhereToWrite {
            path: folder.join(&blank.path),
            line: blank.only_line.unwrap_or(blank.line),
        })
    }

    fn waits_for_the_files(&self, cx: &App) -> bool {
        let live = self.connection.read(cx).live_sessions();
        let session = self.session.as_ref();
        session.is_some_and(|session| live.worktree_listing(session).is_none())
    }

    pub fn blank_card(&self) -> &Entity<BlankCard> {
        &self.blank_card
    }

    pub fn scroll_to_your_part(&mut self, cx: &mut Context<StoryView>) {
        let Some(placed) = self.placed_part.clone() else {
            return;
        };
        let Some(Entry::File(file)) = self.list.entry(&placed.file) else {
            return;
        };
        let (worktree, path) = (file.worktree.clone(), file.changed.path.clone());
        let line = placed.under.map(|line| (line.side(), line.line()));
        self.scroll_to(&worktree, &path, line, cx);
    }

    #[cfg(test)]
    pub fn line_above_your_part(&self) -> Option<usize> {
        let under = self.placed_part.as_ref()?.under.as_ref()?;
        Some(under.line())
    }

    #[cfg(test)]
    pub fn your_only_line(&self) -> Option<usize> {
        let line = self.placed_part.as_ref()?.only_line.as_ref()?;
        Some(line.line())
    }

    fn part_under_the_header(&self, file: &SharedString, shows_lines: bool) -> Option<Div> {
        let placed = self.placed_part.as_ref()?;
        let is_here = placed.file == *file && !(shows_lines && placed.under.is_some());
        is_here.then(|| {
            div()
                .p(px(GAP_AROUND_THE_CARD))
                .child(self.blank_card.clone())
        })
    }

    pub fn merge_order<'a>(&self, cx: &'a App) -> &'a MergeOrder {
        self.merge_order.read(cx).order()
    }

    #[cfg(test)]
    pub fn merge_order_card(&self) -> &Entity<MergeOrderCard> {
        &self.merge_order
    }

    fn show_merge_order(&self, order: MergeOrder, cx: &mut Context<StoryView>) {
        let session = self.session.clone();
        self.merge_order
            .update(cx, |card, cx| card.show(session, order, cx));
    }

    fn sync_merge_order(&mut self, cx: &mut Context<StoryView>) {
        let order = self.merge_order_now(cx);
        if order != *self.merge_order(cx) {
            self.show_merge_order(order, cx);
            self.change_order(cx);
            cx.notify();
        }
    }

    fn merge_order_now(&self, cx: &App) -> MergeOrder {
        let connection = self.connection.read(cx);
        let session = self.session.as_ref();
        let flow = session.and_then(|session| connection.push_flow(session));
        match (flow, self.info(cx)) {
            (Some(flow), Some(info)) => MergeOrder::of(flow, info, connection.refuses_every_push()),
            _ => MergeOrder::default(),
        }
    }

    fn shows_the_story(&self) -> bool {
        self.seen.working.is_empty() && !self.seen.is_open_in_a_cli
    }

    fn read_story(&mut self, cx: &mut Context<StoryView>) {
        let connection = self.connection.read(cx);
        let Some(session) = self.session.clone() else {
            return;
        };
        let version = StoryVersion {
            generation: connection.generation(),
            revision: connection.live_sessions().story_revision(&session),
        };
        let knows_the_arms = self.info(cx).is_some();
        let can_read = connection.state() == LinkState::Connected
            && knows_the_arms
            && self.shows_the_story()
            && !self.list.is_empty();
        let has_it = self.story.asked.is_some_and(|asked| asked.covers(version));
        if !can_read || has_it || self.story.asking.is_some() {
            return;
        }
        let getting = self
            .connection
            .update(cx, |connection, cx| connection.diff_story(session, cx));
        self.story.asking = Some(cx.spawn(async move |view, cx| {
            let got = getting.await;
            view.update(cx, |view, cx| view.finish_reading_story(version, got, cx))
                .ok();
        }));
    }

    fn finish_reading_story(
        &mut self,
        asked: StoryVersion,
        got: Result<DiffStory, CallError>,
        cx: &mut Context<StoryView>,
    ) {
        self.story.asking = None;
        self.story.asked = Some(asked);
        if let Ok(story) = got {
            self.story.asked = Some(StoryVersion {
                revision: story.revision.max(asked.revision),
                ..asked
            });
            self.story.told = Some(story);
            self.change_order(cx);
            cx.notify();
        }
        self.read_story(cx);
    }

    pub fn info<'a>(&self, cx: &'a App) -> Option<&'a SessionInfo> {
        let live = self.connection.read(cx).live_sessions();
        Some(live.session(self.session.as_ref()?)?.info())
    }

    fn order_now(&self, cx: &App) -> StoryOrder {
        let mut order = self.story_order(cx);
        if !self.merge_order(cx).chips.is_empty() && !self.list.is_empty() {
            order.push_merge_order();
        }
        order
    }

    fn story_order(&self, cx: &App) -> StoryOrder {
        let story = self.story.told.as_ref();
        let Some(story) = story.filter(|_| self.shows_the_story()) else {
            return StoryOrder::a_to_z(&self.list);
        };
        let repos: Vec<RepoId> = self
            .info(cx)
            .into_iter()
            .flat_map(|info| &info.repos)
            .map(|listed| listed.repo.clone())
            .collect();
        let told = Told {
            story,
            repos: &repos,
            opened: &self.opened,
        };
        StoryOrder::of_story(&self.list, &told)
    }

    fn change_order(&mut self, cx: &mut Context<StoryView>) {
        let order = self.order_now(cx);
        self.opened
            .extend(order.files_of_open_side_effects().cloned());
        if order.has_the_same_rows_as(&self.order) {
            self.order = order;
            return;
        }
        let reading = self.reading_now(cx);
        let before = mem::replace(&mut self.order, order);
        self.show_files(self.where_it_is_now(reading, &before), cx);
    }

    fn sync_listing(&mut self, cx: &mut Context<StoryView>) {
        let live = self.connection.read(cx).live_sessions();
        let session = self.session.as_ref();
        let listing = session.and_then(|session| live.worktree_listing(session).cloned());
        let older = session.and_then(|session| live.older_changes(session));
        if listing.is_none() && self.listing == Some(Listing::Listed) {
            return self.keep_the_list_until_the_next_one(cx);
        }
        self.set_older(older, cx);
        if listing == self.listing {
            return;
        }
        self.listing = listing;
        if matches!(self.listing, Some(Listing::Failed(_))) {
            self.forget_files(cx);
        }
        cx.notify();
    }

    fn set_older(&mut self, older: Option<OlderChanges>, cx: &mut Context<StoryView>) {
        if older == self.older {
            return;
        }
        if older.is_none() {
            self.changes_ask_error = None;
        }
        self.older = older;
        cx.notify();
    }

    fn keep_the_list_until_the_next_one(&mut self, cx: &mut Context<StoryView>) {
        if let Some(older) = self.older.as_mut().filter(|older| !older.is_loading) {
            older.is_loading = true;
            cx.notify();
        }
    }

    fn watch(&mut self, cx: &mut Context<StoryView>) {
        let connection = self.connection.read(cx);
        if connection.state() != LinkState::Connected {
            return;
        }
        let generation = connection.generation();
        let watched = self.session.clone().map(|session| (session, generation));
        if watched == self.watched {
            return;
        }
        self.watched = watched;
        self.reading.clear();
        self.start_watching(cx);
    }

    fn start_watching(&mut self, cx: &mut Context<StoryView>) {
        let session = self.session.clone();
        self.connection.update(cx, |connection, cx| {
            connection.watch_worktrees(session, cx);
        });
    }

    fn change_list(&mut self, list: StoryList, cx: &mut Context<StoryView>) {
        self.list = list;
        self.contents
            .retain(|key, _| self.list.place(key).is_some());
        self.place_pins();
        self.place_your_part(cx);
        self.change_order(cx);
        let shown: Vec<SharedString> = self
            .contents
            .keys()
            .filter(|key| self.order.shows_lines_of(key))
            .cloned()
            .collect();
        for key in shown {
            self.read_file(&key, cx);
        }
    }

    fn read_file(&mut self, key: &SharedString, cx: &mut Context<StoryView>) {
        let (Some(file), Some(session)) = (self.list.file(key), self.session.clone()) else {
            return;
        };
        let revision = file.changed.revision;
        let is_read = self
            .contents
            .get(key)
            .is_some_and(|read| read.revision >= revision);
        if is_read || self.reading.get(key) == Some(&revision) {
            return;
        }
        let (worktree, path) = (file.worktree.clone(), file.changed.path.clone());
        self.reading.insert(key.clone(), revision);
        let getting = self.connection.update(cx, |connection, cx| {
            connection.file_diff(session, worktree, path, cx)
        });
        let key = key.clone();
        cx.spawn(async move |view, cx| {
            let got = getting.await;
            let reading = key.clone();
            let read = cx
                .background_spawn(async move { read_content(&reading, revision, got) })
                .await;
            view.update(cx, |view, cx| view.finish_reading(key, revision, read, cx))
                .ok();
        })
        .detach();
    }

    fn finish_reading(
        &mut self,
        key: SharedString,
        revision: u64,
        read: Option<ReadContent>,
        cx: &mut Context<StoryView>,
    ) {
        if self.reading.get(&key) != Some(&revision) {
            return;
        }
        self.reading.remove(&key);
        let Some(read) = read else {
            return;
        };
        let reading = self.reading_now(cx);
        self.contents.insert(key, read);
        self.show_files(reading, cx);
        cx.notify();
    }

    fn show_files(&mut self, reading: Reading, cx: &mut Context<StoryView>) {
        let mut files: Vec<DiffFile> = Vec::new();
        let mut shown = Vec::new();
        for (key, row) in self.order.rows() {
            files.extend(story_files::without_lines(key));
            let Row::Entry { entry, fold } = row else {
                continue;
            };
            let text = self.text(entry).filter(|text| !text.rows.is_empty());
            if let Some(text) = text.filter(|_| fold.shows_lines()) {
                files.push(text.file.clone());
                shown.push(text);
            }
        }
        let marks = Marks::of(&shown);
        self.rows = ChangedRows::of(shown.into_iter());
        self.marks = marks;
        self.place_pins();
        self.place_your_part(cx);
        self.diff.update(cx, |diff, cx| diff.set_files(files, cx));
        self.go_to(reading, cx);
    }

    fn content(&self, key: &SharedString) -> Option<&FileContent> {
        Some(&self.contents.get(key)?.content)
    }

    fn text(&self, key: &SharedString) -> Option<&TextDiff> {
        match self.content(key)? {
            FileContent::Text(text) => Some(text),
            FileContent::NoText(_) | FileContent::Failed(_) => None,
        }
    }

    fn reading_now(&self, cx: &App) -> Reading {
        if let Some(target) = &self.scrolling_to {
            return target.clone();
        }
        let line = self.diff.read(cx).top_visible_line(DiffSide::Modified);
        let top = self.top_row.borrow();
        let is_first = |top: &TopRow| self.order.first_row() == Some(&top.row);
        match (top.as_ref(), line) {
            (Some(top), _) if top.space_above >= px(0.) && is_first(top) => Reading::Start,
            (Some(top), Some(line)) if top.space_above >= LESS_THAN_A_LINE => Reading::Line(line),
            (Some(top), _) => Reading::Row(top.row.clone()),
            (None, Some(line)) => Reading::Line(line),
            (None, None) => Reading::Start,
        }
    }

    fn go_to(&mut self, reading: Reading, cx: &mut Context<StoryView>) {
        self.diff.update(cx, |diff, cx| match &reading {
            Reading::Start => {}
            Reading::Row(row) => diff.scroll_to_file(row, cx),
            Reading::Line(line) => {
                diff.scroll_to_line(line.clone(), cx);
            }
        });
        self.scrolling_to = Some(reading);
    }

    fn where_it_is_now(&self, reading: Reading, before: &StoryOrder) -> Reading {
        let row = match &reading {
            Reading::Start => return reading,
            Reading::Line(line) if self.order.shows_lines_of(line.path()) => return reading,
            Reading::Line(line) => self.order.row_that_holds(line.path()),
            Reading::Row(row) => self.order.row_like(row, before),
        };
        row.map_or(Reading::Start, |row| Reading::Row(row.clone()))
    }

    pub fn note(&self, file: &StoryFile) -> Option<FileNote> {
        let works_on_it = file.arms.iter().find(|arm| self.seen.working.contains(arm));
        if let Some(arm) = works_on_it {
            return Some(FileNote::WorkingOnIt(labels::arm_is_on_it(arm)));
        }
        let counts = file.counts();
        let is_empty =
            counts == LineCounts::default() || story_body::has_no_counts(self.content(&file.key));
        (!is_empty).then_some(FileNote::Counts(counts))
    }

    fn pins_on_the_header(
        &self,
        file: &StoryFile,
        after_the_note: f32,
        window: &Window,
        cx: &App,
    ) -> Vec<Stateful<Div>> {
        let mut marks: Vec<_> = self
            .pins
            .placed
            .iter()
            .filter(|placed| placed.file == file.key && placed.place == PinPlace::Header)
            .map(|placed| placed.wanted.mark)
            .collect();
        marks.sort();
        if marks.is_empty() {
            return Vec::new();
        }
        let note = self.note(file);
        let with_no_pins =
            width_with_no_pins(&file.changed.path, note.as_ref(), window, cx) + after_the_note;
        let pins = marks.iter();
        let whole_pins: f32 = pins
            .map(|mark| GAP + width_with_line_gone(*mark, window, cx))
            .sum();
        let text = if with_no_pins + whole_pins <= f32::from(self.width.get()) {
            PinText::NameAndLineGone
        } else {
            PinText::NameWithLineGoneOnHover
        };
        let marks = marks.into_iter().enumerate();
        marks
            .map(|(number, mark)| {
                let id = format!("pin-header-{number}-{}", file.key);
                pin(id.into(), mark, text, cx)
            })
            .collect()
    }

    fn rows_under_lines(&self) -> Vec<DiffAnnotation> {
        let mut rows = self.marks.rows.clone();
        rows.extend(self.lines_with_pins());
        let your_part = self
            .placed_part
            .as_ref()
            .and_then(|part| part.under.as_ref());
        rows.extend(your_part.map(|line| DiffAnnotation::line(YOUR_PART, line.clone())));
        rows
    }

    fn render_row_under(&self, row: &DiffAnnotation, window: &Window, cx: &App) -> AnyElement {
        let Some(line) = row.position() else {
            return div().into_any_element();
        };
        if *row.id() == ElementId::from(YOUR_PART) {
            return card_under(self.blank_card.clone(), self.width.get(), window, cx)
                .into_any_element();
        }
        let marked = self
            .marks
            .render_row(row, line, self.width.get(), window, cx);
        marked.unwrap_or_else(|| self.render_pins(line, window, cx))
    }

    fn lines_with_pins(&self) -> Vec<DiffAnnotation> {
        let mut lines: Vec<&DiffLinePosition> = Vec::new();
        for placed in &self.pins.placed {
            if let PinPlace::Line { line, .. } = &placed.place
                && !lines.contains(&line)
            {
                lines.push(line);
            }
        }
        lines
            .into_iter()
            .map(|line| DiffAnnotation::line(id_at("pins", line), line.clone()))
            .collect()
    }

    fn render_pins(&self, at: &DiffLinePosition, window: &Window, cx: &App) -> AnyElement {
        let mut marks = Vec::new();
        let mut under = LineKind::Unchanged;
        for placed in &self.pins.placed {
            if let PinPlace::Line { line, kind } = &placed.place
                && line == at
            {
                marks.push(placed.wanted.mark);
                under = *kind;
            }
        }
        marks.sort();
        let pins = marks.into_iter().enumerate().map(|(number, mark)| {
            let id = format!("{}-{number}", id_at("pins", at));
            pin(id.into(), mark, PinText::Name, cx)
        });
        pin_row(pins, under, self.width.get(), window, cx).into_any_element()
    }

    fn undo_of(&self, file: &StoryFile, cx: &Context<StoryView>) -> Option<Div> {
        let is_plain = self.seen.plain_folders.has(&file.worktree);
        is_plain.then(|| {
            let controls = self.undo_controls(cx.weak_entity(), cx);
            controls.undo_file(&file.worktree, &file.changed.path, cx)
        })
    }

    fn header(&self, entry: &Entry, window: &Window, cx: &Context<StoryView>) -> Div {
        match entry {
            Entry::File(file) => {
                let path = file.changed.path.clone().into();
                let undo = self.undo_of(file, cx);
                let after_the_note = undo.as_ref().map_or(0., |_| width_of_undo(window, cx));
                let pins = self.pins_on_the_header(file, after_the_note, window, cx);
                file_header(&file.repo.0, path, pins, self.note(file), cx).children(undo)
            }
            Entry::Gone(gone) => {
                let path = labels::home_path(&gone.worktree, env::home_dir().as_deref());
                file_header(&gone.repo.0, path.into(), Vec::new(), None, cx)
            }
        }
    }

    fn render_row(
        &self,
        key: &SharedString,
        window: &Window,
        cx: &Context<StoryView>,
    ) -> AnyElement {
        let content = match self.order.row(key) {
            Some(Row::Why { number }) => {
                let whys = self.story.told.as_ref().map_or(&[][..], |story| &story.why);
                why_row(*number, whys, cx)
                    .debug_selector(|| "story-why".to_string())
                    .into_any_element()
            }
            Some(Row::Heading { number, section }) => {
                heading_row(*number, *section, cx).into_any_element()
            }
            Some(Row::SideEffect {
                repo,
                what,
                is_open,
                ..
            }) => {
                let row = side_effect_row(&repo.0, what.clone(), *is_open, cx);
                self.opens_on_click(row, key, visible(what), cx)
            }
            Some(Row::Entry { entry, fold }) => self.render_entry(key, entry, *fold, window, cx),
            Some(Row::MergeOrder) => self.merge_order.clone().into_any_element(),
            None => div().into_any_element(),
        };
        div()
            .relative()
            .w(self.width.get())
            .block_mouse_except_scroll()
            .child(content)
            .child(self.watch_top_row(key.clone()))
            .into_any_element()
    }

    fn render_entry(
        &self,
        row: &SharedString,
        key: &SharedString,
        fold: Fold,
        window: &Window,
        cx: &Context<StoryView>,
    ) -> AnyElement {
        let Some(entry) = self.list.entry(key) else {
            return div().into_any_element();
        };
        let header = match (entry, fold) {
            (Entry::Gone(_), _) | (_, Fold::AlwaysOpen) => {
                let selector = format!("file-{key}");
                self.header(entry, window, cx)
                    .debug_selector(move || selector)
                    .into_any_element()
            }
            (Entry::File(file), Fold::Open | Fold::Closed) => {
                let path = file.changed.path.clone().into();
                let is_open = fold.shows_lines();
                let undo = self.undo_of(file, cx);
                let undo_width = undo.as_ref().map_or(0., |_| width_of_undo(window, cx));
                let after_the_note = undo_width + GAP + ARROW_WIDTH;
                let pins = self.pins_on_the_header(file, after_the_note, window, cx);
                let note = self.note(file);
                let header =
                    side_effect_file_row(&file.repo.0, path, pins, note, is_open, undo, cx);
                self.opens_on_click(header, row, visible(&file.changed.path), cx)
            }
        };
        let body = fold.shows_lines().then(|| self.render_body(key, cx));
        div()
            .child(header)
            .children(self.part_under_the_header(key, fold.shows_lines()))
            .children(body.flatten())
            .into_any_element()
    }

    fn opens_on_click(
        &self,
        row: Div,
        key: &SharedString,
        name: String,
        cx: &Context<StoryView>,
    ) -> AnyElement {
        let (selector, key) = (key.to_string(), key.clone());
        row.id(key.clone())
            .button_named(name)
            .debug_selector(move || selector)
            .on_click(cx.listener(move |view, _, _, cx| view.open_or_close(&key, cx)))
            .into_any_element()
    }

    fn watch_top_row(&self, row: SharedString) -> impl IntoElement {
        let top_row = Rc::clone(&self.top_row);
        let on_screen = Rc::clone(&self.rows_on_screen);
        canvas(
            move |bounds: Bounds<Pixels>, window, _| {
                let view = window.content_mask().bounds;
                let top_of_view = view.top();
                let shows_its_lines = bounds.bottom() + HEIGHT_OF_A_LINE <= view.bottom();
                if bounds.bottom() > top_of_view && shows_its_lines {
                    on_screen.borrow_mut().insert(row.clone());
                }
                let space_above = bounds.top() - top_of_view;
                let mut top_row = top_row.borrow_mut();
                let is_top = top_row
                    .as_ref()
                    .is_none_or(|top| space_above < top.space_above);
                if bounds.bottom() > top_of_view && is_top {
                    *top_row = Some(TopRow { space_above, row });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn measure_width(&self) -> impl IntoElement {
        let width = Rc::clone(&self.width);
        canvas(
            move |bounds, _, _| width.set(bounds.size.width),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn read_what_shows(&mut self, row: &SharedString, cx: &mut Context<StoryView>) {
        if let Some(Row::Entry { entry, fold }) = self.order.row(row)
            && fold.shows_lines()
        {
            let entry = entry.clone();
            self.read_file(&entry, cx);
        }
    }

    fn body_of(&self, key: &SharedString) -> Option<Body> {
        match self.list.entry(key)? {
            Entry::File(file) => Body::of(file, self.content(key)),
            Entry::Gone(gone) => Some(Body::Gone {
                is_plain: gone.is_plain,
            }),
        }
    }

    fn render_body(&self, key: &SharedString, cx: &Context<StoryView>) -> Option<AnyElement> {
        let body = self.body_of(key)?;
        let ask_error = self.ask_error.as_ref().filter(|(about, _)| about == key);
        let body_of = BodyOf {
            key: key.clone(),
            ask_error: ask_error.map(|(_, error)| error.clone().into()),
            view: cx.weak_entity(),
        };
        Some(body_of.render(body, cx))
    }
}

fn source_of(entry: &Entry, session: &SessionId) -> ErrorSource {
    let session = session.clone();
    match entry {
        Entry::File(file) => ErrorSource::Worktree {
            session,
            worktree: file.worktree.clone(),
            path: Some(file.changed.path.clone()),
        },
        Entry::Gone(gone) => ErrorSource::Worktree {
            session,
            worktree: gone.worktree.clone(),
            path: None,
        },
    }
}

pub fn why_it_failed(error: &CallError) -> String {
    let git = match error {
        CallError::Rpc(error) if error.code == code::GIT_FAILED => {
            error.data_as::<GitFailedData>().map(|git| git.output)
        }
        _ => None,
    };
    let output = git.as_deref().map(str::trim).filter(|git| !git.is_empty());
    output.map_or_else(|| error.to_string(), str::to_string)
}

fn read_content(
    key: &SharedString,
    revision: u64,
    got: Result<FileDiff, CallError>,
) -> Option<ReadContent> {
    match got {
        Ok(diff) => Some(ReadContent {
            revision: diff.revision.max(revision),
            content: FileContent::of(key, &diff),
        }),
        Err(CallError::Closed) => None,
        Err(error) => Some(ReadContent {
            revision,
            content: FileContent::failed(why_it_failed(&error)),
        }),
    }
}

impl ShowsFiles for StoryView {
    fn reading_time(&mut self) -> &mut ReadingTime {
        &mut self.reading_time
    }

    fn files_on_screen(&self, cx: &App) -> Vec<OnScreen> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let diff = self.diff.read(cx);
        let tops = [DiffSide::Original, DiffSide::Modified]
            .into_iter()
            .filter_map(|side| Some(diff.top_visible_line(side)?.path().clone()));
        let rows = self.rows_on_screen.borrow();
        let headers = rows.iter().filter_map(|row| match self.order.row(row)? {
            Row::Entry { entry, .. } => Some(entry.clone()),
            _ => None,
        });
        let keys: HashSet<SharedString> = headers.chain(tops).collect();
        keys.iter()
            .filter(|key| self.order.shows_lines_of(key) && self.text(key).is_some())
            .filter_map(|key| self.list.file(key))
            .map(|file| OnScreen {
                text: FileText {
                    session: session.clone(),
                    repo: file.repo.clone(),
                    path: file.changed.path.clone(),
                    version: file.changed.revision.to_string(),
                },
                lines: file.changed.added.saturating_add(file.changed.removed),
            })
            .collect()
    }

    fn say_you_read(&self, file: LearnerReadParams, cx: &mut Context<StoryView>) {
        self.connection
            .update(cx, |connection, cx| connection.you_read(file, cx));
    }
}

impl Render for StoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<StoryView>) -> impl IntoElement {
        count_while_drawn(self, window, cx);
        self.rows_on_screen.borrow_mut().clear();
        self.top_row.borrow_mut().take();
        self.scrolling_to = None;
        let tops = [DiffSide::Original, DiffSide::Modified]
            .map(|side| self.diff.read(cx).top_visible_line(side));
        let near = self.rows.near(tops.iter().flatten());
        let only_line = self.placed_part.as_ref();
        let only_line = only_line.and_then(|part| part.only_line.as_ref());
        let your_line = only_line.map(|line| color_of_your_line(line, cx));
        let view = cx.entity();
        let with_rows = view.clone();
        let rows_under_lines = self.rows_under_lines();
        let later_rows = LaterRows::of(&rows_under_lines);
        div().size_full().child(self.measure_width()).child(
            Diff::new(&self.diff)
                .border_0()
                .header_visible(false)
                .hunk_separator(DiffHunkSeparator::LineInfo)
                .change_background(false)
                .decorations(near.iter().map(|row| line_color(row, cx)).chain(your_line))
                .span_highlights(near.iter().flat_map(|row| word_colors(row, cx)))
                .annotations(rows_under_lines)
                .render_annotation(move |annotation, window, cx| {
                    let view = with_rows.read(cx);
                    let drawn = view.render_row_under(annotation, window, cx);
                    later_rows.add_the_missing_border(annotation, drawn)
                })
                .notice(move |file, window, cx| {
                    let row = view.update(cx, |view, cx| {
                        view.read_what_shows(file.path(), cx);
                        view.render_row(file.path(), window, cx)
                    });
                    Some(pinned_to_the_left(row))
                }),
        )
    }
}
