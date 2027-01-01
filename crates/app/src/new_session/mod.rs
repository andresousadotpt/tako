pub mod folder_menu;
pub mod layout;
mod no_agent;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui::{
    Anchor, App, AppContext, Context, Entity, EventEmitter, Focusable, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, PathPromptOptions, Render, Styled, Subscription,
    Window, actions, div, px,
};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::popover::Popover;
use tako_protocol::CallError;
use tako_protocol::agent::{Agent, shown_name};
use tako_protocol::model::ModelSetting;
use tako_protocol::types::{BadFolderData, SessionId};

use self::folder_menu::{
    CloseMenu, FIELD_CONTEXT, FolderMenu, FolderMenuEvent, PickRow, SelectNext, SelectPrevious,
};
use self::no_agent::Missing;
use crate::agent_catalog::OpenTheCatalog;
use crate::composer;
use crate::connection::{Connection, note_changed_agent};
use crate::labels;
use crate::link_state::LinkState;
use crate::model_picker::{self, ModelPicks, Picker};
use crate::parts::dropdown::CHEVRON;
use crate::session_header::folders::{BarFolder, folder_badge};
use crate::session_header::{self, fit::FolderForm};
use crate::session_view::{add_paragraph, agent_for_new_arm, is_narrow};
use crate::sessions::folder_name;
use crate::theme::{TakoTheme, hsla};

actions!(new_session, [ChooseAnotherFolder]);

const KEY_CONTEXT: &str = "NewSession";
const FOLDER_CHIP: &str = "folder-button";
const FOLDER_CHIP_WIDTH: f32 = 260.;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-o", ChooseAnotherFolder, Some(KEY_CONTEXT)),
        KeyBinding::new("up", SelectPrevious, FIELD_CONTEXT),
        KeyBinding::new("down", SelectNext, FIELD_CONTEXT),
        KeyBinding::new("enter", PickRow, FIELD_CONTEXT),
        KeyBinding::new("escape", CloseMenu, FIELD_CONTEXT),
    ]);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartTask {
    pub session: SessionId,
    pub prompt: String,
    pub agent: Option<String>,
}

impl EventEmitter<StartTask> for NewSessionView {}
impl EventEmitter<OpenTheCatalog> for NewSessionView {}

struct OpenMenu {
    view: Entity<FolderMenu>,
    _events: Subscription,
}

pub struct NewSessionView {
    connection: Entity<Connection>,
    composer: Entity<TextareaState>,
    is_shown: bool,
    folders: Vec<PathBuf>,
    model: Option<ModelSetting>,
    has_picks: bool,
    agents: Vec<Agent>,
    branches: BTreeMap<PathBuf, String>,
    loaded: Option<u64>,
    menu: Option<OpenMenu>,
    picking_folder: bool,
    folder_error: Option<String>,
    opening: bool,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl NewSessionView {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<NewSessionView>,
    ) -> NewSessionView {
        let composer = cx.new(|cx| composer::text_state(window, cx));
        let subscriptions = vec![
            cx.observe(&connection, |view, _, cx| {
                view.sync(cx);
                cx.notify();
            }),
            cx.subscribe(&connection, |view, _, event, cx| {
                note_changed_agent(&mut view.agents, event);
                cx.notify();
            }),
            cx.subscribe_in(&composer, window, |view, _, event, window, cx| {
                if let InputEvent::PressEnter { shift: false, .. } = event {
                    view.send(window, cx);
                }
            }),
        ];
        NewSessionView {
            connection,
            composer,
            is_shown: false,
            folders: Vec::new(),
            model: None,
            has_picks: false,
            agents: Vec::new(),
            branches: BTreeMap::new(),
            loaded: None,
            menu: None,
            picking_folder: false,
            folder_error: None,
            opening: false,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn show(&mut self, came_from: Option<&SessionId>, cx: &mut Context<NewSessionView>) {
        self.is_shown = true;
        self.loaded = None;
        if !self.has_a_draft(cx) {
            self.use_known_folder(came_from, cx);
        }
        self.sync(cx);
        cx.notify();
    }

    pub fn leave(&mut self, cx: &mut Context<NewSessionView>) {
        self.is_shown = false;
        self.menu = None;
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<NewSessionView>) {
        self.composer
            .update(cx, |composer, cx| composer.focus(window, cx));
    }

    pub fn start_with(
        &mut self,
        folders: Vec<PathBuf>,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<NewSessionView>,
    ) {
        self.folders.clear();
        for folder in folders {
            self.add_folder(folder, cx);
        }
        self.composer.update(cx, |composer, cx| {
            let text = add_paragraph(composer.value().to_string(), prompt);
            composer.set_value(text, window, cx);
        });
        self.focus(window, cx);
    }

    #[cfg(test)]
    pub fn type_text(&self, text: &str, window: &mut Window, cx: &mut Context<NewSessionView>) {
        self.composer.update(cx, |composer, cx| {
            composer.set_value(text.to_string(), window, cx)
        });
    }

    #[cfg(test)]
    pub fn typed(&self, cx: &App) -> String {
        self.composer.read(cx).value().to_string()
    }

    #[cfg(test)]
    pub fn folder_names_and_branches(&self) -> Vec<(String, Option<String>)> {
        self.folders
            .iter()
            .map(|folder| (folder_name(folder), self.branches.get(folder).cloned()))
            .collect()
    }

    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn has_a_draft(&self, cx: &App) -> bool {
        self.has_picks || !self.composer.read(cx).value().is_empty()
    }

    fn use_known_folder(&mut self, came_from: Option<&SessionId>, cx: &App) {
        let known = self.connection.read(cx).folder_for_a_task(came_from);
        self.folders = known.into_iter().map(Path::to_path_buf).collect();
    }

    fn sync(&mut self, cx: &mut Context<NewSessionView>) {
        let connection = self.connection.read(cx);
        let generation = connection.generation();
        if !self.is_shown || connection.state() != LinkState::Connected {
            return;
        }
        if self.folders.is_empty() && !self.has_picks {
            self.use_known_folder(None, cx);
            if !self.folders.is_empty() {
                self.loaded = None;
            }
        }
        if self.loaded == Some(generation) {
            return;
        }
        self.loaded = Some(generation);
        self.connection
            .update(cx, |connection, cx| connection.list_repos(cx));
        self.refresh_agents(cx);
        for folder in self.folders.clone() {
            self.load_branch(folder, cx);
        }
    }

    fn refresh_agents(&mut self, cx: &mut Context<NewSessionView>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_agents(cx));
        cx.spawn(async move |view, cx| {
            if let Ok(listed) = listing.await {
                view.update(cx, |view, cx| {
                    view.agents = listed.agents;
                    view.read_the_catalog_with_no_agent(cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn read_the_catalog_with_no_agent(&self, cx: &mut Context<NewSessionView>) {
        let is_unread = self.connection.read(cx).catalog().last.is_none();
        if is_unread && self.missing(cx).is_some() {
            self.connection
                .update(cx, |connection, cx| connection.read_the_catalog(cx));
        }
    }

    fn missing(&self, cx: &App) -> Option<Missing<'_>> {
        Missing::of(&self.agents, self.agent(cx).as_deref())
    }

    fn load_branch(&mut self, folder: PathBuf, cx: &mut Context<NewSessionView>) {
        let loading = self.connection.update(cx, |connection, cx| {
            connection.repo_branch(folder.clone(), cx)
        });
        cx.spawn(async move |view, cx| {
            let branch = loading.await.ok().and_then(|read| read.branch);
            view.update(cx, |view, cx| {
                match branch {
                    Some(branch) => view.branches.insert(folder, branch),
                    None => view.branches.remove(&folder),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn pick_model(&mut self, model: Option<ModelSetting>, cx: &mut Context<NewSessionView>) {
        self.model = model;
        self.has_picks = true;
        cx.notify();
    }

    pub fn toggle_folder(&mut self, folder: &Path, cx: &mut Context<NewSessionView>) {
        if self.folders.iter().any(|used| used == folder) {
            self.folders.retain(|used| used != folder);
            self.has_picks = true;
            self.error = None;
            cx.notify();
        } else {
            self.add_folder(folder.to_path_buf(), cx);
        }
    }

    pub fn use_only(&mut self, folder: PathBuf, cx: &mut Context<NewSessionView>) {
        self.folders.clear();
        self.add_folder(folder, cx);
    }

    pub fn use_no_folder(&mut self, cx: &mut Context<NewSessionView>) {
        self.folders.clear();
        self.has_picks = true;
        self.error = None;
        cx.notify();
    }

    fn add_folder(&mut self, folder: PathBuf, cx: &mut Context<NewSessionView>) {
        if self.folders.contains(&folder) {
            return;
        }
        self.folders.push(folder.clone());
        self.has_picks = true;
        self.error = None;
        self.load_branch(folder, cx);
        cx.notify();
    }

    pub fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<NewSessionView>) {
        self.focus(window, cx);
        if self.picking_folder {
            return;
        }
        self.picking_folder = true;
        self.folder_error = None;
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(labels::ADD_FOLDER_PROMPT.into()),
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let picked = match picking.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Ok(None),
            };
            view.update(cx, |view, cx| view.folder_chosen(picked, cx))
                .ok();
        })
        .detach();
    }

    fn folder_chosen(
        &mut self,
        picked: Result<Option<PathBuf>, String>,
        cx: &mut Context<NewSessionView>,
    ) {
        self.picking_folder = false;
        match picked {
            Ok(Some(folder)) => self.add_folder(folder, cx),
            Ok(None) => {}
            Err(error) => self.folder_error = Some(error),
        }
        cx.notify();
    }

    pub fn open_menu(&mut self, window: &mut Window, cx: &mut Context<NewSessionView>) {
        let known = self.connection.read(cx).known_folders().clone();
        let folders = self.folders.clone();
        let menu = cx.new(|cx| FolderMenu::new(known, &folders, window, cx));
        menu.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&menu, window, |view, _, event, window, cx| {
            view.on_menu_event(event, window, cx)
        });
        self.menu = Some(OpenMenu {
            view: menu,
            _events: events,
        });
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<NewSessionView>) {
        self.menu = None;
        cx.notify();
    }

    fn on_menu_event(
        &mut self,
        event: &FolderMenuEvent,
        window: &mut Window,
        cx: &mut Context<NewSessionView>,
    ) {
        match event {
            FolderMenuEvent::Toggled(folder) => {
                self.toggle_folder(folder, cx);
                self.check_folders_in_menu(cx);
            }
            FolderMenuEvent::NoFolder => {
                self.use_no_folder(cx);
                self.check_folders_in_menu(cx);
            }
            FolderMenuEvent::ChooseAnother => {
                self.close_menu(cx);
                self.choose_folder(window, cx);
            }
            FolderMenuEvent::Closed => {
                self.close_menu(cx);
                self.focus(window, cx);
            }
        }
    }

    fn check_folders_in_menu(&self, cx: &mut Context<NewSessionView>) {
        if let Some(menu) = &self.menu {
            menu.view
                .update(cx, |menu, cx| menu.check(self.folders.clone(), cx));
        }
    }

    fn on_choose_another_folder(
        &mut self,
        _: &ChooseAnotherFolder,
        window: &mut Window,
        cx: &mut Context<NewSessionView>,
    ) {
        self.close_menu(cx);
        self.choose_folder(window, cx);
    }

    fn can_send(&self, cx: &App) -> bool {
        let has_your_folders = self.has_picks || !self.folders.is_empty();
        let knows_your_folders = self.connection.read(cx).sessions_loaded();
        let can_open = has_your_folders || knows_your_folders;
        !self.opening && can_open && self.missing(cx).is_none()
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<NewSessionView>) {
        let typed = self.composer.read(cx).value().to_string();
        if typed.trim().is_empty() || !self.can_send(cx) {
            return;
        }
        self.opening = true;
        self.error = None;
        let agent = self.agent(cx);
        let folders = self.folders.clone();
        let model = self.model.clone();
        let opening = self.connection.update(cx, |connection, cx| {
            connection.open_new_session(folders, model, cx)
        });
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let opened = opening.await;
            view.update_in(cx, |view, window, cx| {
                view.opened(typed, agent, opened, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn opened(
        &mut self,
        sent: String,
        agent: Option<String>,
        opened: Result<SessionId, CallError>,
        window: &mut Window,
        cx: &mut Context<NewSessionView>,
    ) {
        self.opening = false;
        cx.notify();
        let session = match opened {
            Ok(session) => session,
            Err(error) => {
                self.error = Some(self.why_it_didnt_open(&error));
                return;
            }
        };
        if self.composer.read(cx).value() == sent.as_str() {
            self.composer
                .update(cx, |composer, cx| composer.set_value("", window, cx));
        }
        self.model = None;
        self.has_picks = false;
        cx.emit(StartTask {
            session,
            prompt: sent.trim().to_string(),
            agent,
        });
    }

    fn why_it_didnt_open(&self, error: &CallError) -> String {
        let missing = match error {
            CallError::Rpc(error) => error
                .data_as::<BadFolderData>()
                .map(|data| data.path)
                .filter(|path| self.folders.contains(path)),
            _ => None,
        };
        let Some(folder) = missing
            .as_deref()
            .or(self.folders.first().map(PathBuf::as_path))
        else {
            return error.to_string();
        };
        let home = std::env::home_dir();
        labels::cant_open(&labels::home_path(folder, home.as_deref()), error)
    }

    fn agent(&self, cx: &App) -> Option<String> {
        let your_model = self.connection.read(cx).your_model();
        agent_for_new_arm(self.model.as_ref(), your_model, &self.agents)
    }

    fn model_picker(&self, cx: &App) -> Picker {
        let your_model = self.connection.read(cx).your_model();
        let agent = self.agent(cx);
        Picker::of(
            self.model.as_ref(),
            your_model,
            agent.as_deref(),
            &self.agents,
            &[],
        )
    }

    fn folder_names(&self) -> Vec<String> {
        self.folders
            .iter()
            .map(|folder| folder_name(folder))
            .collect()
    }

    fn header(&self, window: &Window, cx: &Context<NewSessionView>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let form = if is_narrow(window) {
            FolderForm::Badge
        } else {
            FolderForm::WithBranch
        };
        let badges = self.folders.iter().map(|folder| {
            let folder = BarFolder {
                path: folder.clone(),
                branch: self.branches.get(folder).cloned(),
            };
            folder_badge(&folder, form, cx)
        });
        let title = session_header::title(labels::NEW_SESSION, None, cx);
        session_header::top_bar(title, cx)
            .debug_selector(|| "new-session-header".to_string())
            .children(badges)
            .child(session_header::add_folder_button(
                self.picking_folder,
                move |window, cx| {
                    view.update(cx, |view, cx| view.choose_folder(window, cx))
                        .ok();
                },
                cx,
            ))
            .child(session_header::drag_space())
    }

    fn folder_button(&self, cx: &Context<NewSessionView>) -> impl IntoElement {
        let palette = cx.palette();
        let view = cx.entity().downgrade();
        let names = labels::in_folders(&self.folder_names());
        let menu = self.menu.as_ref().map(|menu| menu.view.clone());
        let chip = composer::chip(FOLDER_CHIP, FOLDER_CHIP, cx)
            .accessibility_label(names.clone())
            .max_w(px(FOLDER_CHIP_WIDTH))
            .child(div().min_w_0().truncate().child(names))
            .child(CHEVRON);
        let chip = if menu.is_some() {
            chip.bg(hsla(palette.ice))
                .border_1()
                .border_color(hsla(palette.tako_blue))
        } else {
            chip
        };
        let popover = Popover::new("folder-popover")
            .anchor(Anchor::TopLeft)
            .appearance(false)
            .open(menu.is_some())
            .on_open_change(move |open, window, cx| {
                view.update(cx, |view, cx| {
                    if *open {
                        view.open_menu(window, cx);
                    } else {
                        view.close_menu(cx);
                    }
                })
                .ok();
            })
            .trigger(chip);
        match menu {
            Some(menu) => popover
                .track_focus(&menu.focus_handle(cx))
                .content(move |_, _, _| menu.clone()),
            None => popover,
        }
    }

    fn composer(&self, cx: &Context<NewSessionView>) -> impl IntoElement {
        let missing = self.missing(cx);
        let note = self
            .agent(cx)
            .filter(|_| missing.is_none())
            .map(|agent| labels::new_arm_note(shown_name(&self.agents, &agent)))
            .unwrap_or_default();
        let picks = ModelPicks::new(
            cx.entity(),
            NewSessionView::refresh_agents,
            NewSessionView::pick_model,
        );
        let can_send = self.can_send(cx);
        let chip_without_a_pick = missing
            .as_ref()
            .and_then(|missing| no_agent::chip(missing, cx));
        let agent_chip = match chip_without_a_pick {
            Some(chip) => chip.into_any_element(),
            None => model_picker::render(self.model_picker(cx), Anchor::TopLeft, picks, cx)
                .into_any_element(),
        };
        let no_agent =
            missing.map(|missing| no_agent::draw(missing, &self.agents, &self.connection, cx));
        let view = cx.entity().downgrade();
        let on_send = move |window: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.send(window, cx)).ok();
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .child(
                composer::card(layout::composer_border(cx), cx).child(
                    composer::body()
                        .child(composer::text_field(
                            Textarea::new(&self.composer).appearance(false),
                            cx,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(agent_chip)
                                .child(self.folder_button(cx))
                                .child(composer::note(note, cx))
                                .child(composer::send_button(can_send, on_send, cx)),
                        ),
                ),
            )
            .children(no_agent)
            .children(
                self.error
                    .clone()
                    .map(|error| composer::error("composer-error", error, cx)),
            )
    }
}

impl Render for NewSessionView {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<NewSessionView>,
    ) -> impl IntoElement {
        let subtitle = labels::new_session_folders(&self.folder_names());
        div()
            .debug_selector(|| "new-session-page".to_string())
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(NewSessionView::on_choose_another_folder))
            .flex()
            .flex_col()
            .size_full()
            .bg(hsla(cx.palette().background))
            .child(self.header(window, cx))
            .children(
                self.folder_error
                    .clone()
                    .map(|error| session_header::header_error(error, cx)),
            )
            .child(layout::title_and_composer(subtitle, self.composer(cx), cx))
    }
}
