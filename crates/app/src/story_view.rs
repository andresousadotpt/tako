use std::cell::RefCell;
use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, ScrollHandle, SharedString, Styled, Subscription,
    Window, canvas, div, px,
};
use gpui_component::diff::{
    Diff, DiffDecoration, DiffFile, DiffHunkSeparator, DiffLinePosition, DiffLineRange, DiffSide,
    DiffSpanHighlight, DiffState,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_app::live_sessions::LiveSession;
use tako_app::worktrees::{CantList, Listing, OlderChanges};
use tako_protocol::arm::ArmId;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::diff::FileDiff;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::{GitFailedData, Watching};
use tako_protocol::{CallError, code};

use crate::connection::Connection;
use crate::editor::view::OpenInEditor;
use crate::labels;
use crate::link_state::LinkState;
use crate::parts::file_header::{self, FileNote, file_header};
use crate::session_view::AskAnAgent;
use crate::story_body::{self, Body, BodyOf};
use crate::story_files::{self, ChangedRow, ChangedRows, FileContent, TextDiff};
use crate::story_list::{self, Entry, LineCounts, StoryFile, StoryList};
use crate::theme::{TakoTheme, hsla};
use crate::unlisted_changes;

const LINES_AROUND_A_CHANGE: usize = 3;
const VIEWS_CHEVRON: Pixels = px(28.);
const VIEWS_RIGHT_EDGE: Pixels = px(12.);
const VIEWS_HEADER_PADDING: Pixels = px(4.);

pub struct StoryView {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    watched: Option<(SessionId, u64)>,
    seen: Seen,
    list: StoryList,
    contents: HashMap<SharedString, ReadContent>,
    reading: HashMap<SharedString, u64>,
    rows: ChangedRows,
    diff: Entity<DiffState>,
    top_header: Rc<RefCell<Option<TopHeader>>>,
    scrolling_to: Option<Reading>,
    listing: Option<Listing>,
    older: Option<OlderChanges>,
    output_scroll: ScrollHandle,
    ask_error: Option<(SharedString, String)>,
    changes_ask_error: Option<String>,
    _subscription: Subscription,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Seen {
    worktrees: Vec<(PathBuf, u64, Watching)>,
    working: Vec<ArmId>,
}

struct ReadContent {
    revision: u64,
    content: FileContent,
}

struct TopHeader {
    top: Pixels,
    file: SharedString,
}

#[derive(Clone)]
enum Reading {
    Start,
    File(SharedString),
    Line(DiffLinePosition),
}

impl EventEmitter<AskAnAgent> for StoryView {}

impl EventEmitter<OpenInEditor> for StoryView {}

impl StoryView {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<StoryView>) -> StoryView {
        let subscription = cx.observe(&connection, |view, _, cx| view.sync(cx));
        let diff = cx.new(|cx| {
            DiffState::new([], cx)
                .with_inline_unit(None)
                .with_context_lines(Some(LINES_AROUND_A_CHANGE))
        });
        StoryView {
            connection,
            session: None,
            watched: None,
            seen: Seen::default(),
            list: StoryList::default(),
            contents: HashMap::new(),
            reading: HashMap::new(),
            rows: ChangedRows::default(),
            diff,
            top_header: Rc::default(),
            scrolling_to: None,
            listing: None,
            older: None,
            output_scroll: ScrollHandle::new(),
            ask_error: None,
            changes_ask_error: None,
            _subscription: subscription,
        }
    }

    pub fn session(&self) -> Option<&SessionId> {
        self.session.as_ref()
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<StoryView>) {
        self.session = session;
        self.listing = None;
        self.older = None;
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
        let target = match line {
            Some((side, line)) => Reading::Line(DiffLinePosition::new(key, side, line)),
            None => Reading::File(key),
        };
        self.go_to(target, cx);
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
        let live = self.connection.read(cx).live_sessions().session(session);
        let info = live.map(LiveSession::info);
        let ask = unlisted_changes::ask_about(cant, session.clone(), info);
        cx.emit(ask);
    }

    pub fn ask_an_agent(&self, key: &SharedString, cx: &mut Context<StoryView>) {
        let Some(entry) = self.list.entry(key) else {
            return;
        };
        let (message, output, at) = match (entry, self.content(key)) {
            (Entry::Gone(_), _) => (labels::WORKTREE_GONE, String::new(), Timestamp::now()),
            (Entry::File(_), Some(FileContent::Failed(failure))) => {
                (labels::DIFF_FAILED, failure.message.clone(), failure.at)
            }
            (Entry::File(_), _) => return,
        };
        cx.emit(AskAnAgent {
            source: source_of(entry),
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
                line: None,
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
            ErrorSource::Worktree { worktree, path } => {
                let key = match path {
                    Some(path) => story_list::key_of(worktree, path),
                    None => story_list::key_of_worktree(worktree),
                };
                Some((key, error.clone()))
            }
            ErrorSource::Arm { .. }
            | ErrorSource::File { .. }
            | ErrorSource::Terminal { .. }
            | ErrorSource::Changes { .. }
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
        let Some(session) = &self.session else {
            return;
        };
        let live = self.connection.read(cx).live_sessions();
        if !live.worktrees_are_listed(session) {
            return;
        }
        let worktrees: Vec<_> = live.worktrees(session).collect();
        let seen = Seen {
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
            working: live
                .session(session)
                .into_iter()
                .flat_map(|live| &live.info().arms)
                .filter(|arm| arm.in_turn)
                .map(|arm| arm.arm.clone())
                .collect(),
        };
        if seen == self.seen {
            return;
        }
        let list = StoryList::a_to_z(worktrees);
        self.seen = seen;
        self.change_list(list, cx);
        cx.notify();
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
        if list.keys().eq(self.list.keys()) {
            self.list = list;
        } else {
            let reading = self.reading_now(cx);
            self.list = list;
            self.contents
                .retain(|key, _| self.list.place(key).is_some());
            self.show_files(reading, cx);
        }
        let old: Vec<SharedString> = self.contents.keys().cloned().collect();
        for key in old {
            self.read_file(&key, cx);
        }
    }

    fn read_file(&mut self, key: &SharedString, cx: &mut Context<StoryView>) {
        let Some(file) = self.list.file(key) else {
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
            connection.file_diff(worktree, path, cx)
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
        self.rows = ChangedRows::of(self.list.keys().filter_map(|key| self.text(key)));
        let files: Vec<DiffFile> = self
            .list
            .keys()
            .filter_map(|key| match self.text(key) {
                Some(text) => Some(text.file.clone()),
                None => story_files::without_lines(key),
            })
            .collect();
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
        let header = self.top_header.borrow();
        let place = |key: &SharedString| self.list.place(key);
        match (header.as_ref(), line) {
            (Some(header), Some(line)) if place(&header.file) > place(line.path()) => {
                Reading::Line(line)
            }
            (Some(header), _) => Reading::File(header.file.clone()),
            (None, Some(line)) => Reading::Line(line),
            (None, None) => Reading::Start,
        }
    }

    fn go_to(&mut self, reading: Reading, cx: &mut Context<StoryView>) {
        self.diff.update(cx, |diff, cx| match &reading {
            Reading::Start => {}
            Reading::File(file) => diff.scroll_to_file(file, cx),
            Reading::Line(line) => {
                diff.scroll_to_line(line.clone(), cx);
            }
        });
        self.scrolling_to = Some(reading);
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

    fn header(&self, entry: &Entry, cx: &App) -> Div {
        match entry {
            Entry::File(file) => {
                let path = file.changed.path.clone().into();
                file_header(&file.repo.0, path, self.note(file), cx)
            }
            Entry::Gone(gone) => {
                let path = labels::home_path(&gone.worktree, env::home_dir().as_deref());
                file_header(&gone.repo.0, path.into(), None, cx)
            }
        }
    }

    fn header_in_the_diff(&self, key: &SharedString, cx: &App) -> AnyElement {
        let Some(entry) = self.list.entry(key) else {
            return div().into_any_element();
        };
        let selector = format!("file-{key}");
        div()
            .relative()
            .h(px(file_header::HEIGHT) - VIEWS_HEADER_PADDING * 2.)
            .child(
                self.header(entry, cx)
                    .debug_selector(move || selector)
                    .block_mouse_except_scroll()
                    .absolute()
                    .top(-VIEWS_HEADER_PADDING)
                    .left(-VIEWS_CHEVRON)
                    .right(-VIEWS_RIGHT_EDGE)
                    .w_auto()
                    .child(self.watch_top_header(key.clone())),
            )
            .into_any_element()
    }

    fn watch_top_header(&self, file: SharedString) -> impl IntoElement {
        let top_header = Rc::clone(&self.top_header);
        canvas(
            move |bounds: Bounds<Pixels>, window, _| {
                let is_seen = bounds.bottom() > window.content_mask().bounds.top();
                let mut top_header = top_header.borrow_mut();
                let is_top = top_header
                    .as_ref()
                    .is_none_or(|header| bounds.top() < header.top);
                if is_seen && is_top {
                    *top_header = Some(TopHeader {
                        top: bounds.top(),
                        file,
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn body_of(&self, key: &SharedString) -> Option<Body> {
        match self.list.entry(key)? {
            Entry::File(file) => Body::of(file, self.content(key)),
            Entry::Gone(_) => Some(Body::WorktreeGone),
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

fn source_of(entry: &Entry) -> ErrorSource {
    match entry {
        Entry::File(file) => ErrorSource::Worktree {
            worktree: file.worktree.clone(),
            path: Some(file.changed.path.clone()),
        },
        Entry::Gone(gone) => ErrorSource::Worktree {
            worktree: gone.worktree.clone(),
            path: None,
        },
    }
}

fn why_it_failed(error: &CallError) -> String {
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

fn line_color(row: &ChangedRow, cx: &App) -> DiffDecoration {
    let palette = cx.palette();
    let color = if row.is_removed() {
        palette.error_box
    } else {
        palette.success_box
    };
    let line = DiffLineRange::new(
        row.line.path().clone(),
        row.line.side(),
        row.line.line(),
        row.line.line(),
    );
    DiffDecoration::new(line).with_background(hsla(color))
}

fn word_colors(row: &ChangedRow, cx: &App) -> impl Iterator<Item = DiffSpanHighlight> {
    let palette = cx.palette();
    let color = hsla(if row.is_removed() {
        palette.removed_word
    } else {
        palette.added_word
    });
    row.words.iter().map(move |word| {
        DiffSpanHighlight::new(row.line.clone(), word.clone()).with_background(color)
    })
}

impl Render for StoryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<StoryView>) -> impl IntoElement {
        self.top_header.borrow_mut().take();
        self.scrolling_to = None;
        let tops = [DiffSide::Original, DiffSide::Modified]
            .map(|side| self.diff.read(cx).top_visible_line(side));
        let near = self.rows.near(tops.iter().flatten());
        let header = cx.entity();
        let body = cx.entity();
        div().size_full().child(
            Diff::new(&self.diff)
                .border_0()
                .sticky_header(false)
                .hunk_separator(DiffHunkSeparator::LineInfo)
                .change_background(false)
                .decorations(near.iter().map(|row| line_color(row, cx)))
                .span_highlights(near.iter().flat_map(|row| word_colors(row, cx)))
                .render_header(move |file, _, cx| {
                    header.read(cx).header_in_the_diff(file.path(), cx)
                })
                .notice(move |file, _, cx| {
                    body.update(cx, |view, cx| {
                        view.read_file(file.path(), cx);
                        Some(div().children(view.render_body(file.path(), cx)))
                    })
                }),
        )
    }
}
