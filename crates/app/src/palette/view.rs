mod loops;
mod one_group;
mod symbols;
mod text;

use std::cell::RefCell;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, Entity, EventEmitter, Hsla,
    InteractiveElement, IntoElement, KeyBinding, KeyContext, ParentElement, PathPromptOptions,
    Pixels, Render, Role, ScrollEvent, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, actions, div, point, px,
};
use gpui_component::ActiveTheme;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::kbd::Kbd;
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit_assets::IconName;
use tako_protocol::CallError;
use tako_protocol::file::{FileFindParams, FileFindResult, TextFound};
use tako_protocol::note::NoteId;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::types::SessionId;

use crate::connection::{Connection, ConnectionEvent};
use crate::delete_session::has_a_busy_arm;
use crate::editor::line_colors::LineColors;
use crate::labels;
use crate::labels::palette_loops;
use crate::labels::symbol_search::START_IT_AGAIN;
use crate::link_state::LinkState;
use crate::pages::Page;
use crate::palette::areas::{AreaSearch, PickedArea};
use crate::palette::files::{Answer, FileQuery, FileSearch};
use crate::palette::instead::Instead;
use crate::palette::list::RowScroll;
use crate::palette::loop_rows;
use crate::palette::loops::{LoopSearch, Typed};
use crate::palette::notes::NoteSearch;
use crate::palette::panel;
use crate::palette::registry::{Now, When};
use crate::palette::row::{self, HEADING_HEIGHT, ROW_HEIGHT};
use crate::palette::rows::{
    self, Again, Group, ListedAction, Lists, NewTask, Note, Pick, PickedFile, Row,
};
use crate::palette::symbol_rows;
use crate::palette::symbol_search::SymbolSearch;
use crate::palette::text_rows;
use crate::palette::text_search::{FileLines, TextSearch};
use crate::parts::button::shortcut_hint;
use crate::parts::key_cap::key_cap;
use crate::session_status;
use crate::session_view::SessionView;
use crate::settings_page::sections::Section;
use crate::shortcut;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::workspace::Selection;

pub use self::one_group::OnlyGroup;
#[cfg(test)]
pub use self::symbols::PAUSE_IN_TYPING;

use self::one_group::GroupsShown;

actions!(
    command_palette,
    [
        SelectPrevious,
        SelectNext,
        PickRow,
        StartAsUrgent,
        ChangeChips,
        Dismiss
    ]
);

pub const WIDTH: Pixels = px(600.);
pub const TOP: Pixels = px(150.);
const FIELD_HEIGHT: Pixels = px(56.);
const ERROR_HEIGHT: Pixels = px(29.);
const FOOTER_HEIGHT: Pixels = px(36.);
const LIST_PADDING: Pixels = px(8.);
const BELOW_THE_LINES: Pixels = px(6.);
const LIST_ROOM: Pixels = px(453.);
const BELOW_THE_CARD: Pixels = px(24.);
const RADIUS: Pixels = px(12.);
const BORDER: Pixels = px(1.);
const SCROLL_BAR_WIDTH: Pixels = px(6.);
const SCROLL_BAR_RADIUS: Pixels = px(3.);

const FILES_SHOWN: usize = 10;
pub const WAIT_FOR_FILES: Duration = Duration::from_millis(100);

pub const KEY_CONTEXT: &str = "CommandPalette";
const FIELD_CONTEXT: Option<&str> = Some("CommandPalette > Input");
const WORKSPACE_CONTEXT: &str = "Workspace";

pub fn tallest_card() -> Pixels {
    BORDER * 2. + FIELD_HEIGHT + ERROR_HEIGHT + LIST_PADDING * 2. + LIST_ROOM + FOOTER_HEIGHT
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, FIELD_CONTEXT),
        KeyBinding::new("down", SelectNext, FIELD_CONTEXT),
        KeyBinding::new("enter", PickRow, FIELD_CONTEXT),
        KeyBinding::new("cmd-enter", StartAsUrgent, FIELD_CONTEXT),
        KeyBinding::new("tab", ChangeChips, FIELD_CONTEXT),
        KeyBinding::new("escape", Dismiss, FIELD_CONTEXT),
    ]);
    text::bind_keys(cx);
}

#[derive(Debug, Clone, PartialEq)]
pub enum PaletteEvent {
    Closed,
    RunAction(ListedAction),
    OpenPage(Page),
    OpenSettings,
    OpenSettingsSection(Section),
    OpenSession(SessionId),
    OpenFile(PickedFile),
    OpenNote(NoteId),
    StartATour(PickedArea),
    StartTask { session: SessionId, prompt: String },
    PickTaskFolder { text: String },
    ChangeShortcut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Overlay,
    Panel,
}

impl Place {
    fn room_above(self) -> Pixels {
        match self {
            Place::Overlay => TOP,
            Place::Panel => panel::ABOVE,
        }
    }
}

pub struct OnScreen {
    pub selection: Selection,
    pub session_view: Entity<SessionView>,
}

#[derive(Clone)]
enum Item {
    Heading {
        label: SharedString,
        beside: Option<String>,
    },
    File(Rc<FileLines>),
    Row(usize),
    Note(Note),
}

struct Placed {
    item: Item,
    height: Pixels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chip {
    Loop,
    Folder,
}

struct ChipList {
    chip: Chip,
    task: NewTask,
    field: Entity<InputState>,
    _changes: Subscription,
}

struct PickedFolder(Option<PathBuf>);

pub struct PaletteView {
    connection: Entity<Connection>,
    place: Place,
    session_view: Option<Entity<SessionView>>,
    session: Option<SessionId>,
    on_new_session_page: bool,
    field: Entity<InputState>,
    chip_list: Option<ChipList>,
    loops: LoopSearch,
    waits_for_the_task: bool,
    picked: Option<PickedFolder>,
    groups: Vec<Group>,
    names_only_a_blocked_action: bool,
    selected: Option<usize>,
    error: Option<String>,
    home: Option<PathBuf>,
    opening: Option<Task<()>>,
    files: FileSearch,
    symbols: SymbolSearch,
    asks_after_the_pause: Option<Task<()>>,
    text: TextSearch,
    notes: NoteSearch,
    areas: AreaSearch,
    groups_shown: GroupsShown,
    instead_of_rows: Option<Instead>,
    colors: RefCell<LineColors>,
    enter_waits: Option<Task<()>>,
    enter_waits_for_the_answer: bool,
    you_picked_the_row: bool,
    says_what_opens_tako: bool,
    scroll: RowScroll,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PaletteEvent> for PaletteView {}

impl PaletteView {
    pub fn new(
        connection: Entity<Connection>,
        on_screen: Option<OnScreen>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<PaletteView>,
    ) -> PaletteView {
        let field =
            cx.new(|cx| InputState::new(window, cx).placeholder(labels::PALETTE_PLACEHOLDER));
        field.update(cx, |field, cx| field.focus(window, cx));
        let subscriptions = vec![
            cx.observe(&connection, |palette, _, cx| palette.refresh(cx)),
            cx.subscribe(&connection, |palette, _, event, cx| match event {
                ConnectionEvent::TextFound(found) => {
                    palette.heard_of_text(TextFound::clone(found), cx)
                }
                ConnectionEvent::DefinitionsChanged => palette.loops_changed(cx),
                _ => {}
            }),
            cx.observe_window_activation(window, |palette, window, cx| {
                if window.is_window_active() {
                    palette.finish_the_text_search(cx);
                    palette.try_failed_symbols_again(cx);
                }
            }),
            cx.on_release(PaletteView::stop_the_text_search),
            cx.subscribe(&field, |palette, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    palette.query_changed(cx);
                }
            }),
        ];
        let (selection, session_view) = on_screen
            .map(|shown| (shown.selection, shown.session_view))
            .unzip();
        let on_new_session_page = selection == Some(Selection::Home);
        let session = match selection {
            Some(Selection::Session(session)) => Some(session),
            Some(Selection::Home | Selection::Page(_) | Selection::Settings) | None => None,
        };
        let mut palette = PaletteView {
            connection,
            place,
            session_view,
            session,
            on_new_session_page,
            field,
            chip_list: None,
            loops: LoopSearch::default(),
            waits_for_the_task: false,
            picked: None,
            groups: Vec::new(),
            names_only_a_blocked_action: false,
            selected: None,
            error: None,
            home: std::env::home_dir(),
            opening: None,
            files: FileSearch::default(),
            symbols: SymbolSearch::default(),
            asks_after_the_pause: None,
            text: TextSearch::default(),
            notes: NoteSearch::default(),
            areas: AreaSearch::default(),
            groups_shown: GroupsShown::Every,
            instead_of_rows: None,
            colors: RefCell::default(),
            enter_waits: None,
            enter_waits_for_the_answer: false,
            you_picked_the_row: false,
            says_what_opens_tako: shortcut::say_once_what_opens_tako(cx),
            scroll: RowScroll::default(),
            _subscriptions: subscriptions,
        };
        palette.read_the_loops(cx);
        palette.list_rows(cx);
        palette.selected = palette.first_row();
        palette
    }

    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<PaletteView>) {
        self.shown_field().clone().update(cx, |field, cx| {
            field.set_value(text.to_string(), window, cx)
        });
        self.query_changed(cx);
    }

    fn shown_field(&self) -> &Entity<InputState> {
        self.chip_list
            .as_ref()
            .map_or(&self.field, |list| &list.field)
    }

    #[cfg(test)]
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    #[cfg(test)]
    pub fn instead_of_rows(&self) -> Option<&Instead> {
        self.instead_of_rows.as_ref()
    }

    #[cfg(test)]
    pub fn query(&self, cx: &App) -> String {
        self.shown_field().read(cx).value().to_string()
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.row_at(self.selected?)
    }

    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn row_at(&self, index: usize) -> Option<&Row> {
        self.groups.iter().flat_map(|group| &group.rows).nth(index)
    }

    fn rows_that_run(&self) -> Vec<usize> {
        self.groups
            .iter()
            .flat_map(|group| &group.rows)
            .enumerate()
            .filter(|(_, row)| !row.waits)
            .map(|(index, _)| index)
            .collect()
    }

    fn first_row(&self) -> Option<usize> {
        if self.names_only_a_blocked_action {
            None
        } else {
            self.rows_that_run().first().copied()
        }
    }

    fn linked(&self, cx: &App) -> bool {
        self.connection.read(cx).state() == LinkState::Connected
    }

    fn items(&self) -> Vec<Placed> {
        let mut items = Vec::new();
        let mut index = 0;
        for group in &self.groups {
            if !group.heading.is_empty() {
                items.push(Placed {
                    item: Item::Heading {
                        label: group.heading.clone(),
                        beside: group.count.clone().or(group.more.map(str::to_string)),
                    },
                    height: self.heading_height(group),
                });
            }
            for row in &group.rows {
                if let Pick::Text(line) = &row.pick
                    && line.is_first_in_its_file()
                {
                    items.push(Placed {
                        item: Item::File(Rc::clone(&line.file)),
                        height: row::FILE_HEIGHT,
                    });
                }
                items.push(Placed {
                    item: Item::Row(index),
                    height: row::height(row),
                });
                index += 1;
            }
            items.extend(group.notes.iter().map(|note| Placed {
                item: Item::Note(note.clone()),
                height: self.note_height(),
            }));
        }
        items
    }

    fn heading_height(&self, group: &Group) -> Pixels {
        match self.groups_shown.only() {
            None => row::heading_height(group),
            Some(_) => row::SMALL_HEADING_HEIGHT,
        }
    }

    fn note_height(&self) -> Pixels {
        match self.groups_shown.only() {
            None => ROW_HEIGHT,
            Some(_) => row::SMALL_NOTE_HEIGHT,
        }
    }

    fn list_rows(&mut self, cx: &App) {
        let connection = self.connection.read(cx);
        let query = self.shown_field().read(cx).value();
        let now = self.now(cx);
        let asking = session_status::asking_lines(connection);
        let folder = self.task_folder(cx);
        let lists = Lists {
            now: &now,
            sessions: connection.sessions(),
            asking: &asking,
            repos: connection.repos(),
            home: self.home.as_deref(),
            linked: self.linked(cx),
            folder: folder.as_deref(),
            loops: self.loops.shown(),
            files: self.files.shown(),
            symbols: self.symbols.shown(),
            text: self.text.shown(),
            notes: self.notes.shown(),
            areas: self.areas.found(),
        };
        let name = |folder: &Path| rows::name_in_a_sentence(folder, &lists);
        let only_group = self.groups_shown.only().map(|group| match group {
            OnlyGroup::Symbols => symbol_rows::list(&query, lists.symbols, &name),
            OnlyGroup::Text => {
                let session = self.session_to_search(cx);
                let folders = session.map_or(&[][..], |session| &session.folders);
                text_rows::list(&query, lists.text, folders, &name, lists.home)
            }
        });
        if let Some(listed) = only_group {
            let (groups, instead) = match listed {
                Ok(group) => (vec![group], None),
                Err(instead) => (Vec::new(), Some(instead)),
            };
            self.groups = groups;
            self.instead_of_rows = instead;
            self.names_only_a_blocked_action = false;
            return;
        }
        let waits_for_the_task = self.chip_list.is_none()
            && matches!(Typed::read(&query), Typed::WholeName(name) if !loop_rows::opens_the_pick(name));
        let (groups, names_only_a_blocked_action) = match &self.chip_list {
            Some(list) => {
                let group = match list.chip {
                    Chip::Loop => loop_rows::for_a_task(&query, &list.task, &lists),
                    Chip::Folder => rows::folders(&query, &list.task.in_words(), &lists),
                };
                (vec![group], false)
            }
            None => (
                rows::groups(&query, &lists),
                rows::names_only_a_blocked_action(&query, &lists),
            ),
        };
        self.groups = groups;
        self.names_only_a_blocked_action = names_only_a_blocked_action;
        self.waits_for_the_task = waits_for_the_task;
    }

    fn task_folder(&self, cx: &App) -> Option<PathBuf> {
        if let Some(PickedFolder(folder)) = &self.picked {
            return folder.clone();
        }
        let connection = self.connection.read(cx);
        let known = connection.folder_for_a_task(self.session.as_ref());
        known.map(Path::to_path_buf)
    }

    fn repo_or_folder(&self, cx: &App) -> RepoOrFolder {
        let live = self.connection.read(cx).live_sessions();
        let session = self.session.as_ref().and_then(|open| live.session(open));
        session
            .map(|session| session.info().repo_or_folder())
            .unwrap_or_default()
    }

    fn now(&self, cx: &App) -> Now {
        let anywhere = Now {
            linked: self.linked(cx),
            window_open: self.session_view.is_some(),
            on_new_session_page: self.on_new_session_page,
            session_open: self.session.is_some(),
            own: self.repo_or_folder(cx),
            has_files_to_search: self.session_to_search(cx).is_some(),
            ..Now::default()
        };
        let Some(session_view) = &self.session_view else {
            return anywhere;
        };
        let session_view = session_view.read(cx);
        Now {
            has_an_arm: session_view.has_an_arm(cx),
            arm_running: session_view.has_a_running_arm(cx),
            arm_works: self
                .session
                .as_ref()
                .is_some_and(|session| has_a_busy_arm(self.connection.read(cx), session)),
            modes: session_view.offered_modes(),
            why_no_mode: session_view.why_a_mode_isnt_offered(cx),
            open_code: session_view.open_code(cx),
            ..anywhere
        }
    }

    fn query_changed(&mut self, cx: &mut Context<PaletteView>) {
        self.enter_waits = None;
        self.enter_waits_for_the_answer = false;
        self.you_picked_the_row = false;
        self.search(cx);
        self.list_rows(cx);
        self.selected = self.first_row();
        self.error = None;
        self.scroll.to_the_top();
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<PaletteView>) {
        self.search(cx);
        self.list_rows_again(cx);
    }

    fn list_rows_again(&mut self, cx: &mut Context<PaletteView>) {
        let selected = self.selected_row().map(|row| row::row_id(&row.pick));
        self.list_rows(cx);
        self.select_row_named(selected);
        cx.notify();
    }

    fn search(&mut self, cx: &mut Context<PaletteView>) {
        if self.groups_shown == GroupsShown::Every {
            if PullRequestLink::parse(&self.field.read(cx).value()).is_some() {
                self.notes.clear();
                self.areas.clear();
                return self.files.clear();
            }
            self.search_files(cx);
            self.search_notes(cx);
            self.search_areas(cx);
            self.read_the_loops(cx);
        }
        self.look_for_symbols(cx);
        self.look_for_the_text(cx);
    }

    fn search_files(&mut self, cx: &mut Context<PaletteView>) {
        let text = self.text_to_find(cx);
        let linked = self.linked(cx);
        let connection = self.connection.read(cx);
        match connection.session_to_search(self.session.as_ref()) {
            Some(summary) if !text.is_empty() => {
                if linked {
                    let session = summary.session.clone();
                    self.files.want(FileQuery { session, text });
                } else {
                    self.files.wait_for_takod(&summary.folders);
                }
            }
            _ => self.files.clear(),
        }
        self.find_files(cx);
    }

    fn find_files(&mut self, cx: &mut Context<PaletteView>) {
        let Some(query) = self.files.next_call() else {
            return;
        };
        let params = FileFindParams {
            session: query.session,
            query: query.text,
            limit: Some(FILES_SHOWN),
        };
        let finding = self
            .connection
            .update(cx, |connection, cx| connection.find_files(params, cx));
        cx.spawn(async move |palette, cx| {
            let found = finding.await;
            palette
                .update(cx, |palette, cx| palette.files_found(found, cx))
                .ok();
        })
        .detach();
    }

    fn search_notes(&mut self, cx: &mut Context<PaletteView>) {
        let text = self.text_to_find(cx);
        if text.is_empty() {
            return self.notes.clear();
        }
        self.notes.want(text);
        self.find_notes(cx);
    }

    fn find_notes(&mut self, cx: &mut Context<PaletteView>) {
        if !self.linked(cx) {
            return;
        }
        let Some(params) = self.notes.next_call() else {
            return;
        };
        let connection = self.connection.clone();
        let finding = connection.update(cx, |connection, cx| connection.search_docs(params, cx));
        cx.spawn(async move |palette, cx| {
            let found = finding.await;
            palette
                .update(cx, |palette, cx| {
                    palette.notes.answer(found);
                    palette.find_notes(cx);
                    palette.list_rows_again(cx);
                })
                .ok();
        })
        .detach();
    }

    fn search_areas(&mut self, cx: &mut Context<PaletteView>) {
        let text = self.text_to_find(cx);
        if text.is_empty() {
            return self.areas.clear();
        }
        self.areas.want(text);
        self.find_areas(cx);
    }

    fn find_areas(&mut self, cx: &mut Context<PaletteView>) {
        if !self.linked(cx) {
            return;
        }
        let Some(params) = self.areas.next_call() else {
            return;
        };
        let connection = self.connection.clone();
        let finding = connection.update(cx, |connection, cx| connection.learner_graph(params, cx));
        cx.spawn(async move |palette, cx| {
            let found = finding.await;
            palette
                .update(cx, |palette, cx| {
                    palette.areas.answer(found);
                    palette.find_areas(cx);
                    palette.list_rows_again(cx);
                })
                .ok();
        })
        .detach();
    }

    fn files_found(
        &mut self,
        found: Result<FileFindResult, CallError>,
        cx: &mut Context<PaletteView>,
    ) {
        let answer = self.files.answer(found);
        self.find_files(cx);
        if answer == Answer::Old {
            return;
        }
        self.list_rows_again(cx);
        self.select_the_file_you_typed(cx);
        if self.enter_waits.is_some() {
            self.finish_enter(cx);
        }
    }

    fn select_the_file_you_typed(&mut self, cx: &App) {
        if self.you_picked_the_row {
            return;
        }
        let typed = self.field.read(cx).value();
        let typed = typed.trim();
        let is_typed = |row: &Row| row.title.eq_ignore_ascii_case(typed);
        if self.selected_row().is_some_and(is_typed) {
            return;
        }
        let mut rows = self.groups.iter().flat_map(|group| &group.rows);
        let named = rows.find(|row| row.is_a_file_called(typed));
        if let Some(row_id) = named.map(|row| row::row_id(&row.pick)) {
            self.select_row_named(Some(row_id));
            self.scroll.reveal(self.items_of_selected());
        }
    }

    fn select_row_named(&mut self, row_id: Option<String>) {
        self.selected = self
            .groups
            .iter()
            .flat_map(|group| &group.rows)
            .position(|row| !row.waits && Some(row::row_id(&row.pick)) == row_id)
            .or_else(|| self.first_row());
    }

    fn show_list_at(&mut self, row_id: String, window: &Window, cx: &mut Context<PaletteView>) {
        self.query_changed(cx);
        self.select_row_named(Some(row_id));
        self.fit_list(window);
        self.scroll.reveal(self.items_of_selected());
    }

    fn selected_task(&self) -> Option<&NewTask> {
        match &self.selected_row()?.pick {
            Pick::NewSession(task) => Some(task),
            _ => None,
        }
    }

    pub fn change_chips(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        match self.chip_list.as_ref().map(|list| list.chip) {
            Some(Chip::Folder) => {}
            Some(Chip::Loop) => self.change_folder(window, cx),
            None if self.selected_task().is_none() => {}
            None if self.can_change_the_loop() => self.open_chip_list(Chip::Loop, window, cx),
            None => self.change_folder(window, cx),
        }
    }

    fn can_change_the_loop(&self) -> bool {
        let has_a_prompt = self
            .selected_task()
            .is_some_and(|task| !task.prompt.is_empty());
        has_a_prompt && self.loops.shown().found().is_some()
    }

    fn change_folder(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        if !self.connection.read(cx).repos().is_empty() {
            self.open_folder_list(window, cx);
            return;
        }
        if self.chip_list.take().is_some() {
            self.go_back_to_the_task(window, cx);
        }
        self.pick_task_folder(cx);
    }

    pub fn open_folder_list(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        self.open_chip_list(Chip::Folder, window, cx);
    }

    fn open_chip_list(&mut self, chip: Chip, window: &mut Window, cx: &mut Context<PaletteView>) {
        if self.opening.is_some() {
            return;
        }
        let open = self.chip_list.as_ref().map(|list| &list.task);
        let Some(task) = open.or(self.selected_task()).cloned() else {
            return;
        };
        let (placeholder, in_use) = match chip {
            Chip::Loop => (palette_loops::SEARCH, row::loop_row_id(task.runs.name())),
            Chip::Folder => {
                let folder = task.folder.clone().map_or(Pick::NoFolder, Pick::Folder);
                (labels::FOLDERS_PLACEHOLDER, row::row_id(&folder))
            }
        };
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        field.update(cx, |field, cx| field.focus(window, cx));
        let changes = cx.subscribe(&field, |palette, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                palette.query_changed(cx);
            }
        });
        self.chip_list = Some(ChipList {
            chip,
            task,
            field,
            _changes: changes,
        });
        self.show_list_at(in_use, window, cx);
    }

    fn go_back_to_the_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.focus(window, cx));
        self.show_list_at(row::NEW_SESSION_ROW.to_string(), window, cx);
    }

    fn use_folder(
        &mut self,
        folder: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<PaletteView>,
    ) {
        self.picked = Some(PickedFolder(folder));
        if self.chip_list.take().is_some() {
            self.go_back_to_the_task(window, cx);
        }
    }

    fn select(&mut self, index: usize, cx: &mut Context<PaletteView>) {
        let runs = self.row_at(index).is_some_and(|row| !row.waits);
        if runs && self.selected != Some(index) {
            self.selected = Some(index);
            self.you_picked_the_row = true;
            cx.notify();
        }
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<PaletteView>) {
        let rows = self.rows_that_run();
        if rows.is_empty() {
            return;
        }
        let now = rows.iter().position(|index| Some(*index) == self.selected);
        let next = match now {
            Some(now) => (now as isize + step).rem_euclid(rows.len() as isize) as usize,
            None if step > 0 => 0,
            None => rows.len() - 1,
        };
        self.select(rows[next], cx);
        self.scroll.reveal(self.items_of_selected());
    }

    fn items_of_selected(&self) -> Range<usize> {
        let items = self.items();
        let row = items
            .iter()
            .position(
                |placed| matches!(placed.item, Item::Row(index) if Some(index) == self.selected),
            )
            .unwrap_or_default();
        let headings = items[..row]
            .iter()
            .rev()
            .take_while(|placed| matches!(placed.item, Item::Heading { .. } | Item::File(_)))
            .count();
        row - headings..row + 1
    }

    fn enter_pressed(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        if self.waits_for_the_newest_answer() {
            return;
        }
        let on_a_task = self
            .selected_row()
            .is_some_and(|row| matches!(row.pick, Pick::NewSession(_)));
        let a_file_may_match =
            self.files.is_on_its_way() && rows::only_new_session_matches(&self.groups);
        if !on_a_task || !a_file_may_match {
            self.pick(window, cx);
        } else if self.enter_waits.is_none() {
            self.enter_waits = Some(cx.spawn(async move |palette, cx| {
                cx.background_executor().timer(WAIT_FOR_FILES).await;
                palette
                    .update(cx, |palette, cx| palette.finish_enter(cx))
                    .ok();
            }));
        }
    }

    fn finish_enter(&mut self, cx: &mut Context<PaletteView>) {
        self.enter_waits = None;
        let query = self.field.read(cx).value();
        let answered = !self.files.is_on_its_way();
        let named = answered.then(|| rows::file_your_text_names(&query, &self.groups));
        if let Some(file) = named.flatten() {
            self.open_file(file, cx);
        } else if let Some(Pick::NewSession(task)) = self.selected_row().map(|row| &row.pick) {
            self.start_task(task.clone(), cx);
        }
    }

    pub fn pick(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        let Some(pick) = self.selected_row().map(|row| row.pick.clone()) else {
            return;
        };
        match pick {
            Pick::Action(action) => self.run(action, window, cx),
            Pick::Page(page) => cx.emit(PaletteEvent::OpenPage(page)),
            Pick::Settings(section) => cx.emit(PaletteEvent::OpenSettingsSection(section)),
            Pick::Session(session) => cx.emit(PaletteEvent::OpenSession(session)),
            Pick::Repo(folder) => self.open_folder(folder, cx),
            Pick::NoFolder => self.use_folder(None, window, cx),
            Pick::Folder(folder) => self.use_folder(Some(folder), window, cx),
            Pick::File(file) => self.open_file(file, cx),
            Pick::Symbol(symbol) => self.open_file(symbol.file, cx),
            Pick::Text(line) => self.open_file(line.to_open(), cx),
            Pick::NewSession(task) | Pick::Urgent(task) => self.start_task(task, cx),
            Pick::Loop(picked) => self.pick_a_loop(&picked, window, cx),
            Pick::Note(note) => cx.emit(PaletteEvent::OpenNote(note)),
            Pick::Area(area) => cx.emit(PaletteEvent::StartATour(area)),
            Pick::PullRequest(link) => self.read_pull_request(link, cx),
            Pick::FilesLater => {}
        }
    }

    fn run(&mut self, action: ListedAction, window: &mut Window, cx: &mut Context<PaletteView>) {
        match OnlyGroup::that_shows_with((action.0.action)().as_ref()) {
            Some(group) => {
                self.type_text("", window, cx);
                self.show_only(group, window, cx);
            }
            None => cx.emit(PaletteEvent::RunAction(action)),
        }
    }

    fn start_task(&mut self, task: NewTask, cx: &mut Context<PaletteView>) {
        let prompt = task.prompt_with_its_loop();
        let folder = task.folder;
        let knows_your_folders = self.connection.read(cx).sessions_loaded();
        if folder.is_none() && self.picked.is_none() && !knows_your_folders {
            return;
        }
        let folders = folder.clone().into_iter().collect();
        let open = |connection: &mut Connection, cx: &mut Context<Connection>| {
            connection.open_new_session(folders, None, cx)
        };
        self.open(folder, Some(prompt), open, cx);
    }

    fn open_file(&mut self, file: PickedFile, cx: &mut Context<PaletteView>) {
        if self.opening.is_some() {
            return;
        }
        self.error = None;
        let path = file.path.clone();
        let looking = cx.background_spawn(async move { is_gone(&path) });
        self.opening = Some(cx.spawn(async move |palette, cx| {
            let gone = looking.await;
            palette
                .update(cx, |palette, cx| {
                    palette.opening = None;
                    if gone {
                        palette.error = Some(labels::FILE_GONE.to_string());
                        cx.notify();
                    } else {
                        cx.emit(PaletteEvent::OpenFile(file));
                    }
                })
                .ok();
        }));
    }

    pub fn pick_task_folder(&mut self, cx: &mut Context<PaletteView>) {
        if self.opening.is_some() {
            return;
        }
        if self.place == Place::Panel {
            let text = self.field.read(cx).value().to_string();
            cx.emit(PaletteEvent::PickTaskFolder { text });
            return;
        }
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(labels::PICK_A_FOLDER.into()),
        });
        self.opening = Some(cx.spawn(async move |palette, cx| {
            let picked = match picking.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Ok(None),
            };
            palette
                .update(cx, |palette, cx| palette.task_folder_picked(picked, cx))
                .ok();
        }));
    }

    fn task_folder_picked(
        &mut self,
        picked: Result<Option<PathBuf>, String>,
        cx: &mut Context<PaletteView>,
    ) {
        self.opening = None;
        match picked {
            Ok(Some(folder)) => {
                self.picked = Some(PickedFolder(Some(folder)));
                self.error = None;
                self.refresh(cx);
            }
            Ok(None) => {}
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<PaletteView>) {
        let opened = folder.clone();
        let open = |connection: &mut Connection, cx: &mut Context<Connection>| {
            connection.open_session(opened, cx)
        };
        self.open(Some(folder), None, open, cx);
    }

    fn open(
        &mut self,
        folder: Option<PathBuf>,
        prompt: Option<String>,
        open: impl FnOnce(
            &mut Connection,
            &mut Context<Connection>,
        ) -> Task<Result<SessionId, CallError>>,
        cx: &mut Context<PaletteView>,
    ) {
        if self.opening.is_some() {
            return;
        }
        self.error = None;
        let opening = self.connection.update(cx, open);
        self.opening = Some(cx.spawn(async move |palette, cx| {
            let opened = opening.await;
            palette
                .update(cx, |palette, cx| {
                    palette.opened(folder.as_deref(), prompt, opened, cx)
                })
                .ok();
        }));
    }

    fn read_pull_request(&mut self, link: PullRequestLink, cx: &mut Context<PaletteView>) {
        if self.opening.is_some() {
            return;
        }
        self.error = None;
        let opening = self.connection.update(cx, |connection, cx| {
            connection.read_pull_request(link.clone(), cx)
        });
        self.opening = Some(cx.spawn(async move |palette, cx| {
            let opened = opening.await;
            palette
                .update(cx, |palette, cx| {
                    palette.opening = None;
                    match opened {
                        Ok(session) => cx.emit(PaletteEvent::OpenSession(session)),
                        Err(error) => {
                            let name = format!("#{}", link.number);
                            palette.error = Some(labels::cant_open(&name, &error));
                            cx.notify();
                        }
                    }
                })
                .ok();
        }));
    }

    fn opened(
        &mut self,
        folder: Option<&Path>,
        prompt: Option<String>,
        opened: Result<SessionId, CallError>,
        cx: &mut Context<PaletteView>,
    ) {
        self.opening = None;
        match opened {
            Ok(session) => cx.emit(match prompt {
                Some(prompt) => PaletteEvent::StartTask { session, prompt },
                None => PaletteEvent::OpenSession(session),
            }),
            Err(error) => {
                self.error = Some(match folder {
                    Some(folder) => {
                        let folder = labels::home_path(folder, self.home.as_deref());
                        labels::cant_open(&folder, &error)
                    }
                    None => error.to_string(),
                });
                cx.notify();
            }
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        if self.chip_list.take().is_some() {
            self.go_back_to_the_task(window, cx);
        } else if self.groups_shown.only().is_some() || self.field.read(cx).value().is_empty() {
            cx.emit(PaletteEvent::Closed);
        } else {
            self.type_text("", window, cx);
        }
    }

    fn fit_list(&self, window: &Window) {
        let heights = self.items().iter().map(|placed| placed.height).collect();
        let error = self.error.as_ref().map_or(px(0.), |_| ERROR_HEIGHT);
        let switches = self
            .groups_shown
            .switches()
            .map_or(px(0.), |_| text::switches_height());
        let above = self.place.room_above();
        let taken = above
            + FIELD_HEIGHT
            + switches
            + error
            + LIST_PADDING * 2.
            + FOOTER_HEIGHT
            + BELOW_THE_CARD;
        let free = window.viewport_size().height - taken;
        let least = HEADING_HEIGHT + ROW_HEIGHT;
        self.scroll
            .fit(heights, free.clamp(least, LIST_ROOM - switches));
    }

    fn render_field(&self, cx: &Context<PaletteView>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(FIELD_HEIGHT)
            .px(px(18.))
            .when(self.groups_shown.switches().is_none(), |field| {
                field.border_b_1().border_color(hsla(cx.palette().border))
            })
            .child(row::icon(IconName::Search, cx))
            .child(
                Input::new(self.shown_field())
                    .appearance(false)
                    .flex_1()
                    .p_0()
                    .text_role(TextRole::Search, cx),
            )
            .child(key_cap("esc", cx))
    }

    fn render_error(&self, error: String, cx: &Context<PaletteView>) -> impl IntoElement {
        div()
            .debug_selector(|| "palette-error".to_string())
            .flex_none()
            .h(ERROR_HEIGHT)
            .px(px(18.))
            .pt_3()
            .truncate()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().error))
            .child(error)
    }

    fn render_list(&self, window: &Window, cx: &Context<PaletteView>) -> impl IntoElement {
        let items = self.items();
        let shown = self.scroll.shown();
        let scrolls = self.scroll.scrolls();
        let below = self
            .groups_shown
            .only()
            .map_or(LIST_PADDING, |_| BELOW_THE_LINES);
        let lines: Vec<AnyElement> = items[shown]
            .iter()
            .map(|Placed { item, height }| match item {
                Item::Heading { label, beside } => {
                    row::heading(label.clone(), beside.clone(), *height, cx)
                }
                Item::File(file) => row::file(file, cx),
                Item::Row(index) => self.render_row(*index, window, cx),
                Item::Note(note) => self.render_note(note, *height, cx),
            })
            .collect();
        div()
            .relative()
            .flex_none()
            .child(
                div()
                    .id("palette-list")
                    .debug_selector(|| "palette-list".to_string())
                    .role(Role::ListBox)
                    .aria_label(labels::COMMAND_PALETTE)
                    .flex()
                    .flex_col()
                    .p(LIST_PADDING)
                    .pb(below)
                    .when(scrolls, |list| {
                        list.h(self.scroll.room() + LIST_PADDING + below).pr_4()
                    })
                    .children(lines)
                    .on_scroll(cx.listener(|palette, event: &ScrollEvent, _, cx| {
                        let distance = event.delta.pixel_delta(ROW_HEIGHT).y;
                        if palette.scroll.scroll_by(distance) {
                            cx.notify();
                        }
                        cx.stop_propagation();
                    })),
            )
            .when(scrolls, |list| list.child(self.render_scroll_bar(cx)))
    }

    fn render_note(&self, note: &Note, height: Pixels, cx: &Context<PaletteView>) -> AnyElement {
        let line = row::note(note, height, cx);
        let (again, label) = match note {
            Note::ErrorToTryAgain { again, .. } => (again.clone(), labels::TRY_AGAIN),
            Note::StoppedServer { server, .. } => (Again::Server(server.clone()), START_IT_AGAIN),
            Note::Info(_) | Note::Detail(_) | Note::Error(_) => return line.into_any_element(),
        };
        let try_again = row::try_again(&again, label, cx)
            .on_click(cx.listener(move |palette, _, _, cx| palette.try_again(again.clone(), cx)));
        line.child(try_again).into_any_element()
    }

    fn try_again(&mut self, again: Again, cx: &mut Context<PaletteView>) {
        match again {
            Again::Text => self.try_the_text_again(cx),
            Again::Symbols => self.try_the_symbols_again(cx),
            Again::Server(server) => self.start_the_server_again(server, cx),
        }
    }

    fn render_row(&self, index: usize, window: &Window, cx: &Context<PaletteView>) -> AnyElement {
        let Some(row) = self.row_at(index) else {
            return div().into_any_element();
        };
        let selected = Some(index) == self.selected;
        let changes_folder = selected && row.card && matches!(row.pick, Pick::NewSession(_));
        let keys = if row.waits {
            None
        } else if changes_folder {
            Some(labels::TAB_TO_CHANGE.to_string())
        } else {
            shortcut(&row.pick, window)
        };
        let line = if let Pick::Text(found) = &row.pick {
            let theme = &cx.theme().highlight_theme;
            let path = &found.file.path_in_folder;
            let mut colors = self.colors.borrow_mut();
            let colors = colors.if_ready(found.in_all, path, &row.title, theme);
            row::line_of_text(row, found, colors, selected, cx)
        } else {
            row::row(row, selected, keys, cx)
        };
        line.on_mouse_move(cx.listener(move |palette, _, _, cx| palette.select(index, cx)))
            .on_click(cx.listener(move |palette, _, window, cx| {
                palette.select(index, cx);
                if palette.selected == Some(index) {
                    palette.pick(window, cx);
                }
            }))
            .into_any_element()
    }

    fn render_scroll_bar(&self, cx: &Context<PaletteView>) -> impl IntoElement {
        let palette = cx.palette();
        let thumb = hsla(palette.faint);
        div()
            .id("palette-scroll-bar")
            .debug_selector(|| "palette-scroll-bar".to_string())
            .track_scroll(self.scroll.track())
            .absolute()
            .top_1()
            .bottom_1()
            .right_0p5()
            .w(SCROLL_BAR_WIDTH)
            .rounded(SCROLL_BAR_RADIUS)
            .bg(hsla(palette.fill))
            .child(
                Scrollbar::vertical(&self.scroll)
                    .id("palette-scroll-thumb")
                    .mode(ScrollbarMode::Always)
                    .styles(|styles| {
                        let track = gpui::transparent_black();
                        styles
                            .track(|style| style.width(SCROLL_BAR_WIDTH).bg(track))
                            .track_hover(|style| style.bg(track))
                            .track_active(|style| style.bg(track))
                            .thumb(|style| {
                                style
                                    .bg(thumb)
                                    .width(SCROLL_BAR_WIDTH)
                                    .inset(px(0.))
                                    .radius(SCROLL_BAR_RADIUS)
                            })
                            .thumb_hover(|style| style.bg(thumb))
                            .thumb_active(|style| style.bg(thumb))
                    }),
            )
    }

    fn render_footer(&self, cx: &Context<PaletteView>) -> impl IntoElement {
        let palette = cx.palette();
        div()
            .debug_selector(|| "palette-footer".to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(FOOTER_HEIGHT)
            .px(px(18.))
            .rounded_b(RADIUS - BORDER)
            .border_t_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .children(
                self.footer_hints()
                    .into_iter()
                    .map(|hint| shortcut_hint(hint, cx)),
            )
            .children(match (self.shortcut_note(cx), self.tab_hint()) {
                (Some(note), _) => Some(render_shortcut_note(note, cx).into_any_element()),
                (None, Some(hint)) => Some(shortcut_hint(hint, cx).ml_auto().into_any_element()),
                (None, None) => None,
            })
    }

    pub fn shortcut_note(&self, cx: &App) -> Option<String> {
        shortcut::why_it_doesnt_work(cx).or_else(|| {
            let opens_tako = shortcut::what_opens_tako(cx);
            opens_tako.filter(|_| self.says_what_opens_tako)
        })
    }

    pub fn is_starting_something(&self) -> bool {
        self.opening.is_some() || self.enter_waits.is_some()
    }

    pub fn footer_hints(&self) -> Vec<&'static str> {
        if self.groups_shown.only().is_some() {
            return one_group::footer_hints(self.selected.is_some());
        }
        if self.waits_for_the_task && self.selected.is_some() {
            return vec![palette_loops::TYPE_WHAT_TO_DO];
        }
        let enter = self.selected_row().map(|row| enter_hint(&row.pick));
        let picks_a_chip = self.chip_list.is_some();
        let has_one_row = self
            .selected_row()
            .is_some_and(|row| matches!(row.pick, Pick::PullRequest(_)));
        let has_rows = self.groups.iter().any(|group| !group.rows.is_empty());
        let moves = has_rows && !has_one_row && (!picks_a_chip || enter.is_some());
        moves
            .then_some(labels::MOVE_HINT)
            .into_iter()
            .chain(enter)
            .chain(picks_a_chip.then_some(labels::BACK_HINT))
            .collect()
    }

    pub fn tab_hint(&self) -> Option<&'static str> {
        match self.chip_list.as_ref().map(|list| list.chip) {
            Some(Chip::Loop) => Some(palette_loops::CHANGE_FOLDER),
            Some(Chip::Folder) => None,
            None if self.can_change_the_loop() => Some(palette_loops::CHANGE_LOOP),
            None => None,
        }
    }
}

fn render_shortcut_note(note: String, cx: &Context<PaletteView>) -> impl IntoElement {
    div()
        .debug_selector(|| "palette-shortcut-note".to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .ml_auto()
        .child(shortcut_hint(note, cx))
        .child(
            div()
                .id("change-shortcut")
                .debug_selector(|| "change-shortcut".to_string())
                .role(Role::Link)
                .cursor_pointer()
                .text_role(TextRole::Section, cx)
                .text_color(hsla(cx.palette().tako_blue_text))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::ChangeShortcut)))
                .child(labels::CHANGE_SHORTCUT),
        )
}

fn enter_hint(pick: &Pick) -> &'static str {
    match pick {
        Pick::NewSession(_) | Pick::Urgent(_) | Pick::Area(_) => labels::START_HINT,
        Pick::Loop(_) | Pick::NoFolder | Pick::Folder(_) => labels::PICK_HINT,
        Pick::Action(_) => labels::RUN_HINT,
        Pick::Page(_)
        | Pick::Settings(_)
        | Pick::Session(_)
        | Pick::Repo(_)
        | Pick::PullRequest(_)
        | Pick::File(_)
        | Pick::FilesLater
        | Pick::Symbol(_)
        | Pick::Text(_)
        | Pick::Note(_) => labels::OPEN_HINT,
    }
}

fn is_gone(file: &Path) -> bool {
    match file.symlink_metadata() {
        Ok(found) => !found.is_file(),
        Err(error) => matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        ),
    }
}

fn shortcut(pick: &Pick, window: &Window) -> Option<String> {
    let action = match pick {
        Pick::Action(action) => action,
        Pick::Urgent(_) => return Some(palette_loops::URGENT_KEYS.to_string()),
        _ => return None,
    };
    let place = match action.0.when {
        When::OnCode | When::OnRustCode => crate::editor::view::KEY_CONTEXT,
        _ => WORKSPACE_CONTEXT,
    };
    let action = (action.0.action)();
    let context = KeyContext::parse(place).ok()?;
    let binding =
        window.highest_precedence_binding_for_action_in_context(action.as_ref(), context)?;
    binding
        .keystrokes()
        .first()
        .map(|keystroke| Kbd::format(keystroke.inner()))
}

fn shadow(cx: &App) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: Hsla::black().opacity(cx.palette().dim_alpha),
        offset: point(px(0.), px(24.)),
        blur_radius: px(60.),
        spread_radius: px(0.),
        inset: false,
    }]
}

impl Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) -> impl IntoElement {
        self.fit_list(window);
        let palette = cx.palette();
        div()
            .id("command-palette")
            .debug_selector(|| "command-palette".to_string())
            .key_context(KEY_CONTEXT)
            .on_action(
                cx.listener(|palette, _: &SelectPrevious, _, cx| palette.move_selection(-1, cx)),
            )
            .on_action(cx.listener(|palette, _: &SelectNext, _, cx| palette.move_selection(1, cx)))
            .on_action(
                cx.listener(|palette, _: &PickRow, window, cx| palette.enter_pressed(window, cx)),
            )
            .on_action(cx.listener(|palette, _: &StartAsUrgent, _, cx| palette.start_as_urgent(cx)))
            .on_action(
                cx.listener(|palette, _: &ChangeChips, window, cx| {
                    palette.change_chips(window, cx)
                }),
            )
            .on_action(cx.listener(|palette, _: &Dismiss, window, cx| palette.dismiss(window, cx)))
            .on_action(cx.listener(PaletteView::turn_with_a_key))
            .flex()
            .flex_col()
            .w(WIDTH)
            .overflow_hidden()
            .rounded(RADIUS)
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .shadow(shadow(cx))
            .child(self.render_field(cx))
            .children(
                self.groups_shown
                    .switches()
                    .map(|switches| self.render_switches(switches, cx)),
            )
            .children(self.error.clone().map(|error| self.render_error(error, cx)))
            .when(self.shows_a_line_below_the_switches(), |card| {
                card.child(text::below_the_switches(cx))
            })
            .child(match self.instead_of_rows.clone() {
                None => self.render_list(window, cx).into_any_element(),
                Some(Instead::Message(message)) => {
                    one_group::render_message(message, cx).into_any_element()
                }
                Some(Instead::Finding(text)) => {
                    one_group::render_finding(text, cx).into_any_element()
                }
                Some(Instead::WrongPattern(error)) => {
                    text::render_wrong_pattern(error, cx).into_any_element()
                }
            })
            .child(self.render_footer(cx))
    }
}
