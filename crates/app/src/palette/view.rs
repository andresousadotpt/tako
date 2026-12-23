use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, Entity, EventEmitter, Hsla,
    InteractiveElement, IntoElement, KeyBinding, KeyContext, ParentElement, PathPromptOptions,
    Pixels, Render, Role, ScrollEvent, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, actions, div, point, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::kbd::Kbd;
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit_assets::IconName;
use tako_protocol::CallError;
use tako_protocol::file::{FileFindParams, FileFindResult};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::delete_session::has_a_busy_arm;
use crate::labels;
use crate::link_state::LinkState;
use crate::pages::Page;
use crate::palette::files::{Answer, FileQuery, FileSearch};
use crate::palette::list::RowScroll;
use crate::palette::panel;
use crate::palette::registry::{Now, When};
use crate::palette::row::{self, HEADING_HEIGHT, ROW_HEIGHT};
use crate::palette::rows::{
    self, Group, ListedAction, Lists, NewTask, Note, Pick, PickedFile, Row,
};
use crate::parts::button::shortcut_hint;
use crate::parts::key_cap::key_cap;
use crate::session_status;
use crate::session_view::SessionView;
use crate::shortcut;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::workspace::Selection;

actions!(
    command_palette,
    [SelectPrevious, SelectNext, PickRow, ChangeFolder, Dismiss]
);

pub const WIDTH: Pixels = px(600.);
pub const TOP: Pixels = px(150.);
const FIELD_HEIGHT: Pixels = px(56.);
const ERROR_HEIGHT: Pixels = px(29.);
const FOOTER_HEIGHT: Pixels = px(36.);
const LIST_PADDING: Pixels = px(8.);
const LIST_ROOM: Pixels = px(453.);
const BELOW_THE_CARD: Pixels = px(24.);
const RADIUS: Pixels = px(12.);
const BORDER: Pixels = px(1.);
const SCROLL_BAR_WIDTH: Pixels = px(6.);
const SCROLL_BAR_RADIUS: Pixels = px(3.);

const FILES_SHOWN: usize = 10;
pub const WAIT_FOR_FILES: Duration = Duration::from_millis(100);

const KEY_CONTEXT: &str = "CommandPalette";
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
        KeyBinding::new("tab", ChangeFolder, FIELD_CONTEXT),
        KeyBinding::new("escape", Dismiss, FIELD_CONTEXT),
    ]);
}

#[derive(Debug, Clone, PartialEq)]
pub enum PaletteEvent {
    Closed,
    RunAction(ListedAction),
    OpenPage(Page),
    OpenSession(SessionId),
    OpenFile(PickedFile),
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
    Heading(SharedString, Pixels),
    Row(usize),
    Note(Note),
}

struct FolderList {
    task: String,
    field: Entity<InputState>,
    _changes: Subscription,
}

pub struct PaletteView {
    connection: Entity<Connection>,
    place: Place,
    session_view: Option<Entity<SessionView>>,
    session: Option<SessionId>,
    on_new_session_page: bool,
    field: Entity<InputState>,
    folder_list: Option<FolderList>,
    picked_folder: Option<PathBuf>,
    groups: Vec<Group>,
    names_only_a_blocked_action: bool,
    selected: Option<usize>,
    error: Option<String>,
    home: Option<PathBuf>,
    opening: Option<Task<()>>,
    files: FileSearch,
    enter_waits: Option<Task<()>>,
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
            Some(Selection::Home | Selection::Page(_)) | None => None,
        };
        let mut palette = PaletteView {
            connection,
            place,
            session_view,
            session,
            on_new_session_page,
            field,
            folder_list: None,
            picked_folder: None,
            groups: Vec::new(),
            names_only_a_blocked_action: false,
            selected: None,
            error: None,
            home: std::env::home_dir(),
            opening: None,
            files: FileSearch::default(),
            enter_waits: None,
            you_picked_the_row: false,
            says_what_opens_tako: shortcut::say_once_what_opens_tako(cx),
            scroll: RowScroll::default(),
            _subscriptions: subscriptions,
        };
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
        self.folder_list
            .as_ref()
            .map_or(&self.field, |list| &list.field)
    }

    #[cfg(test)]
    pub fn groups(&self) -> &[Group] {
        &self.groups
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

    fn items(&self) -> Vec<Item> {
        let mut next_row = 0..;
        self.groups
            .iter()
            .flat_map(|group| {
                let rows = next_row.by_ref().take(group.rows.len()).map(Item::Row);
                let heading = Item::Heading(group.heading.clone(), row::heading_height(group));
                std::iter::once(heading)
                    .chain(rows)
                    .chain(group.notes.iter().cloned().map(Item::Note))
                    .collect::<Vec<Item>>()
            })
            .collect()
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
            files: self.files.shown(),
        };
        let (groups, names_only_a_blocked_action) = match &self.folder_list {
            Some(list) => (vec![rows::folders(&query, &list.task, &lists)], false),
            None => (
                rows::groups(&query, &lists),
                rows::names_only_a_blocked_action(&query, &lists),
            ),
        };
        self.groups = groups;
        self.names_only_a_blocked_action = names_only_a_blocked_action;
    }

    fn task_folder(&self, cx: &App) -> Option<PathBuf> {
        let known = self
            .connection
            .read(cx)
            .folder_for_a_task(self.session.as_ref());
        self.picked_folder
            .clone()
            .or_else(|| known.map(Path::to_path_buf))
    }

    fn now(&self, cx: &App) -> Now {
        let anywhere = Now {
            linked: self.linked(cx),
            window_open: self.session_view.is_some(),
            on_new_session_page: self.on_new_session_page,
            session_open: self.session.is_some(),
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
        self.you_picked_the_row = false;
        self.search_files(cx);
        self.list_rows(cx);
        self.selected = self.first_row();
        self.error = None;
        self.scroll.to_the_top();
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<PaletteView>) {
        self.search_files(cx);
        self.list_rows_again(cx);
    }

    fn list_rows_again(&mut self, cx: &mut Context<PaletteView>) {
        let selected = self.selected_row().map(|row| row::row_id(&row.pick));
        self.list_rows(cx);
        self.select_row_named(selected);
        cx.notify();
    }

    fn search_files(&mut self, cx: &mut Context<PaletteView>) {
        let text = self.field.read(cx).value().trim().to_string();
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

    fn show_list_at(&mut self, pick: &Pick, window: &Window, cx: &mut Context<PaletteView>) {
        self.query_changed(cx);
        self.select_row_named(Some(row::row_id(pick)));
        self.fit_list(window);
        self.scroll.reveal(self.items_of_selected());
    }

    fn task_with_folders(&self, cx: &App) -> Option<&NewTask> {
        let Pick::NewSession(task) = &self.selected_row()?.pick else {
            return None;
        };
        let has_folders = !self.connection.read(cx).repos().is_empty();
        (has_folders && task.folder.is_some()).then_some(task)
    }

    fn change_folder(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        let on_a_task = self
            .selected_row()
            .is_some_and(|row| matches!(row.pick, Pick::NewSession(_)));
        if self.task_with_folders(cx).is_some() {
            self.open_folder_list(window, cx);
        } else if on_a_task {
            self.pick_task_folder(cx);
        }
    }

    pub fn open_folder_list(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        if self.opening.is_some() {
            return;
        }
        let Some(NewTask {
            prompt,
            folder: Some(folder),
        }) = self.task_with_folders(cx).cloned()
        else {
            return;
        };
        let field =
            cx.new(|cx| InputState::new(window, cx).placeholder(labels::FOLDERS_PLACEHOLDER));
        field.update(cx, |field, cx| field.focus(window, cx));
        let changes = cx.subscribe(&field, |palette, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                palette.query_changed(cx);
            }
        });
        self.folder_list = Some(FolderList {
            task: prompt,
            field,
            _changes: changes,
        });
        self.show_list_at(&Pick::Folder(folder), window, cx);
    }

    fn close_folder_list(&mut self, list: FolderList, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.focus(window, cx));
        let task = Pick::NewSession(NewTask {
            prompt: list.task,
            folder: None,
        });
        self.show_list_at(&task, window, cx);
    }

    fn use_folder(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<PaletteView>) {
        self.picked_folder = Some(folder);
        if let Some(list) = self.folder_list.take() {
            self.close_folder_list(list, window, cx);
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
            .position(|item| matches!(item, Item::Row(index) if Some(*index) == self.selected))
            .unwrap_or_default();
        let under_a_heading = row > 0 && matches!(items[row - 1], Item::Heading(..));
        if under_a_heading {
            row - 1..row + 1
        } else {
            row..row + 1
        }
    }

    fn enter_pressed(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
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
            Pick::Action(action) => cx.emit(PaletteEvent::RunAction(action)),
            Pick::Page(page) => cx.emit(PaletteEvent::OpenPage(page)),
            Pick::Session(session) => cx.emit(PaletteEvent::OpenSession(session)),
            Pick::Repo(folder) => self.open_folder(folder, None, cx),
            Pick::Folder(folder) => self.use_folder(folder, window, cx),
            Pick::File(file) => self.open_file(file, cx),
            Pick::NewSession(task) => self.start_task(task, cx),
            Pick::FilesLater => {}
        }
    }

    fn start_task(&mut self, task: NewTask, cx: &mut Context<PaletteView>) {
        match task.folder {
            Some(folder) => self.open_folder(folder, Some(task.prompt), cx),
            None => self.pick_task_folder(cx),
        }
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
                self.picked_folder = Some(folder);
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

    fn open_folder(
        &mut self,
        folder: PathBuf,
        prompt: Option<String>,
        cx: &mut Context<PaletteView>,
    ) {
        if self.opening.is_some() {
            return;
        }
        self.error = None;
        let opening = self.connection.update(cx, |connection, cx| {
            if prompt.is_some() {
                connection.open_new_session(vec![folder.clone()], None, cx)
            } else {
                connection.open_session(folder.clone(), cx)
            }
        });
        self.opening = Some(cx.spawn(async move |palette, cx| {
            let opened = opening.await;
            palette
                .update(cx, |palette, cx| {
                    palette.opened(&folder, prompt, opened, cx)
                })
                .ok();
        }));
    }

    fn opened(
        &mut self,
        folder: &Path,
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
                let folder = labels::home_path(folder, self.home.as_deref());
                self.error = Some(labels::cant_open(&folder, &error));
                cx.notify();
            }
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        if let Some(list) = self.folder_list.take() {
            self.close_folder_list(list, window, cx);
        } else if self.field.read(cx).value().is_empty() {
            cx.emit(PaletteEvent::Closed);
        } else {
            self.type_text("", window, cx);
        }
    }

    fn fit_list(&self, window: &Window) {
        let heights = self
            .items()
            .iter()
            .map(|item| match item {
                Item::Heading(_, height) => *height,
                Item::Row(index) => self.row_at(*index).map_or(ROW_HEIGHT, row::height),
                Item::Note(_) => ROW_HEIGHT,
            })
            .collect();
        let error = self.error.as_ref().map_or(px(0.), |_| ERROR_HEIGHT);
        let above = self.place.room_above();
        let taken =
            above + FIELD_HEIGHT + error + LIST_PADDING * 2. + FOOTER_HEIGHT + BELOW_THE_CARD;
        let free = window.viewport_size().height - taken;
        self.scroll
            .fit(heights, free.clamp(HEADING_HEIGHT + ROW_HEIGHT, LIST_ROOM));
    }

    fn render_field(&self, cx: &Context<PaletteView>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(FIELD_HEIGHT)
            .px(px(18.))
            .border_b_1()
            .border_color(hsla(cx.palette().border))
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
        let lines: Vec<AnyElement> = items[shown]
            .iter()
            .map(|item| match item {
                Item::Heading(label, height) => row::heading(label.clone(), *height, cx),
                Item::Row(index) => self.render_row(*index, window, cx),
                Item::Note(note) => row::note(note, cx),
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
                    .when(scrolls, |list| {
                        list.h(self.scroll.room() + LIST_PADDING * 2.).pr_4()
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

    fn render_row(&self, index: usize, window: &Window, cx: &Context<PaletteView>) -> AnyElement {
        let Some(row) = self.row_at(index) else {
            return div().into_any_element();
        };
        let selected = Some(index) == self.selected;
        let changes_folder = selected && row.card && self.task_with_folders(cx).is_some();
        let keys = if row.waits {
            None
        } else if changes_folder {
            Some(labels::TAB_TO_CHANGE.to_string())
        } else {
            shortcut(&row.pick, window)
        };
        row::row(row, selected, keys, cx)
            .on_mouse_move(cx.listener(move |palette, _, _, cx| palette.select(index, cx)))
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
            .children(
                self.shortcut_note(cx)
                    .map(|note| render_shortcut_note(note, cx)),
            )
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
        let enter = self.selected_row().map(|row| enter_hint(&row.pick));
        let picks_folders = self.folder_list.is_some();
        let moves = !picks_folders || enter.is_some();
        moves
            .then_some(labels::MOVE_HINT)
            .into_iter()
            .chain(enter)
            .chain(picks_folders.then_some(labels::BACK_HINT))
            .collect()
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
        Pick::NewSession(task) if task.folder.is_none() => labels::PICK_A_FOLDER_HINT,
        Pick::NewSession(_) => labels::START_HINT,
        Pick::Folder(_) => labels::PICK_HINT,
        Pick::Action(_) => labels::RUN_HINT,
        Pick::Page(_) | Pick::Session(_) | Pick::Repo(_) | Pick::File(_) | Pick::FilesLater => {
            labels::OPEN_HINT
        }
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
    let Pick::Action(action) = pick else {
        return None;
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
            .on_action(cx.listener(|palette, _: &ChangeFolder, window, cx| {
                palette.change_folder(window, cx)
            }))
            .on_action(cx.listener(|palette, _: &Dismiss, window, cx| palette.dismiss(window, cx)))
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
            .children(self.error.clone().map(|error| self.render_error(error, cx)))
            .child(self.render_list(window, cx))
            .child(self.render_footer(cx))
    }
}
