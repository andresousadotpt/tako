use std::cmp::Reverse;
use std::path::{Path, PathBuf};

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Subscription,
    Task, Window,
};
use gpui_component::input::{InputEvent, InputState};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::CallError;
use tako_protocol::arm_file::{ArmFileList, ArmFileListParams, ArmOffPlace, ArmSetOffParams};
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::definition::DefinitionKind;
use tako_protocol::loop_file::LoopList;
use tako_protocol::storage::{FileError, RepoId};
use tako_protocol::types::SessionId;

use self::arm_rows::{ArmRow, arm_rows};
use self::canvas::OpenCanvas;
use self::loop_rows::{LoopRow, loop_rows};
use self::new_file::{NewFile, Original};
use crate::connection::{Connection, ConnectionEvent};
use crate::labels::{EVERYWHERE, in_repo, in_your_time};
use crate::link_state::LinkState;
use crate::loop_canvas::LoopCanvas;
use crate::parts::repo_badge::{name_of_repo, repo_name};
use crate::session_view::AskAnAgent;
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

mod arm_rows;
mod canvas;
pub mod default_loop;
mod form;
pub mod labels;
mod loop_rows;
pub mod nearest;
pub mod new_file;
pub mod not_trusted;
mod table;
mod view;

const MENU_WIDTH: f32 = 208.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Arms,
    Loops,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Show {
    Repo(PathBuf),
    Global,
    AllRepos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MenuOf {
    Repos,
    Loops,
    DefaultLoop,
    Arm {
        name: String,
        folder: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pick {
    Show(PathBuf),
    CopyTheStagesOf(Original),
    DefaultLoop(String),
    Turn { is_off: bool, place: ArmOffPlace },
}

struct OpenMenu {
    of: MenuOf,
    picks: Vec<Pick>,
    view: Entity<ChoiceMenu>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    generation: u64,
    params: ArmFileListParams,
}

struct RepoChoice {
    repo: RepoId,
    folder: PathBuf,
}

struct Group<Row> {
    folder: Option<PathBuf>,
    rows: Vec<Row>,
}

pub struct ArmsPage {
    connection: Entity<Connection>,
    search: Entity<InputState>,
    tab: Tab,
    picked: Option<Show>,
    session: Option<SessionId>,
    arms: ArmFileList,
    loops: LoopList,
    asked: Option<Asked>,
    is_open: bool,
    menu: Option<OpenMenu>,
    cant_list: Option<String>,
    trouble: Option<(DefinitionKind, String, String)>,
    form: Option<NewFile>,
    canvas: Option<OpenCanvas>,
    canvas_you_left: Option<Entity<LoopCanvas>>,
    ask_error: Option<(PathBuf, String)>,
    reading: Task<()>,
    turning: Task<()>,
    creating: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<AskAnAgent> for ArmsPage {}

impl ArmsPage {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) -> ArmsPage {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH_ARMS));
        let subscriptions = [
            cx.observe(&connection, |page, _, cx| {
                page.read(cx);
                cx.notify();
            }),
            cx.subscribe(&connection, |page, _, event, cx| {
                if matches!(event, ConnectionEvent::DefinitionsChanged) {
                    page.read_again(cx);
                }
            }),
            cx.subscribe(&search, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        ArmsPage {
            connection,
            search,
            tab: Tab::Arms,
            picked: None,
            session: None,
            arms: ArmFileList::default(),
            loops: LoopList::default(),
            asked: None,
            is_open: false,
            menu: None,
            cant_list: None,
            trouble: None,
            form: None,
            canvas: None,
            canvas_you_left: None,
            ask_error: None,
            reading: Task::ready(()),
            turning: Task::ready(()),
            creating: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn came_from(&mut self, session: SessionId) {
        self.session = Some(session);
    }

    pub fn open(&mut self, cx: &mut Context<ArmsPage>) {
        self.is_open = true;
        self.asked = None;
        self.connection.update(cx, |connection, cx| {
            connection.list_repos(cx);
            connection.list_agents(cx).detach();
        });
        self.read(cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<ArmsPage>) {
        self.is_open = false;
        self.close_the_canvas(cx);
        self.menu = None;
        self.form = None;
        self.trouble = None;
        self.ask_error = None;
    }

    pub fn pick_tab(&mut self, tab: Tab, cx: &mut Context<ArmsPage>) {
        self.tab = tab;
        cx.notify();
    }

    pub fn show(&mut self, show: Show, cx: &mut Context<ArmsPage>) {
        self.picked = Some(show);
        self.read(cx);
        cx.notify();
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<ArmsPage>,
    ) {
        self.ask_error = error.and_then(|(source, reason)| match source {
            ErrorSource::File { path } => Some((path.clone(), reason.clone())),
            _ => None,
        });
        cx.notify();
    }

    fn shown(&self, cx: &Context<ArmsPage>) -> Show {
        self.picked
            .clone()
            .or_else(|| self.first_repo(cx).map(Show::Repo))
            .unwrap_or(Show::Global)
    }

    fn first_repo(&self, cx: &Context<ArmsPage>) -> Option<PathBuf> {
        let connection = self.connection.read(cx);
        let is_known = |folder: &&PathBuf| {
            let mut repos = connection.known_folders().repos.iter();
            repos.any(|repo| repo.folders.contains(folder))
        };
        let of_the_session = self
            .live_session(cx)
            .and_then(|session| connection.session(&session))
            .and_then(|session| session.your_folders().find(is_known).cloned());
        of_the_session.or_else(|| self.repos(cx).into_iter().next().map(|repo| repo.folder))
    }

    fn live_session(&self, cx: &Context<ArmsPage>) -> Option<SessionId> {
        let connection = self.connection.read(cx);
        self.session
            .clone()
            .filter(|session| connection.session(session).is_some())
    }

    fn repos(&self, cx: &Context<ArmsPage>) -> Vec<RepoChoice> {
        let known = self.connection.read(cx).known_folders();
        let mut repos: Vec<RepoChoice> = known
            .repos
            .iter()
            .filter_map(|listed| {
                Some(RepoChoice {
                    repo: listed.repo.clone(),
                    folder: listed.folders.first()?.clone(),
                })
            })
            .collect();
        repos.sort_by_key(|repo| Reverse(known.last_used.get(&repo.folder).copied()));
        repos
    }

    fn name_of(&self, folder: &Path, cx: &Context<ArmsPage>) -> String {
        let known = self.connection.read(cx).known_folders();
        let listed = known
            .repos
            .iter()
            .find(|repo| repo.folders.iter().any(|own| own == folder));
        match listed {
            Some(listed) => name_of_repo(&listed.repo, cx),
            None => tako_terminal::visible(repo_name(&folder.display().to_string())),
        }
    }

    fn folders(&self, cx: &Context<ArmsPage>) -> Vec<PathBuf> {
        match self.shown(cx) {
            Show::Repo(folder) => vec![folder],
            Show::Global => Vec::new(),
            Show::AllRepos => self.repos(cx).into_iter().map(|repo| repo.folder).collect(),
        }
    }

    fn read(&mut self, cx: &mut Context<ArmsPage>) {
        let connection = self.connection.read(cx);
        if !self.is_open || connection.state() != LinkState::Connected {
            return;
        }
        let asked = Asked {
            generation: connection.generation(),
            params: ArmFileListParams {
                folders: self.folders(cx),
                session: self.live_session(cx),
            },
        };
        if self.asked.as_ref() != Some(&asked) {
            self.asked = Some(asked);
            self.read_again(cx);
        }
    }

    fn read_again(&mut self, cx: &mut Context<ArmsPage>) {
        let Some(asked) = self.asked.clone().filter(|_| self.is_open) else {
            return;
        };
        let listing = self.connection.update(cx, |connection, cx| {
            connection.list_definitions(asked.params, cx)
        });
        self.reading = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| page.listed(listed, cx)).ok();
        });
    }

    fn listed(
        &mut self,
        listed: Result<(ArmFileList, LoopList), CallError>,
        cx: &mut Context<ArmsPage>,
    ) {
        match listed {
            Ok((arms, loops)) => {
                self.give_the_canvas(&arms, cx);
                self.arms = arms;
                self.loops = loops;
                self.cant_list = None;
            }
            Err(CallError::Closed) => {}
            Err(error) => self.cant_list = Some(labels::cant_list(&error.to_string())),
        }
        cx.notify();
    }

    fn groups<Row>(
        &self,
        rows_in: impl Fn(Option<&Path>) -> Vec<Row>,
        is_the_repo_s: impl Fn(&Row) -> bool,
        cx: &Context<ArmsPage>,
    ) -> Vec<Group<Row>> {
        let group = |folder: Option<PathBuf>| Group {
            rows: rows_in(folder.as_deref()),
            folder,
        };
        match self.shown(cx) {
            Show::Repo(folder) => vec![group(Some(folder))],
            Show::Global => vec![group(None)],
            Show::AllRepos => {
                let of_the_repos = self.repos(cx).into_iter().map(|repo| {
                    let mut group = group(Some(repo.folder));
                    group.rows.retain(&is_the_repo_s);
                    group
                });
                std::iter::once(group(None))
                    .chain(of_the_repos.filter(|group| {
                        let folder = group.folder.as_deref();
                        !group.rows.is_empty()
                            || folder.is_some_and(|folder| self.is_off_until_you_trust_it(folder))
                    }))
                    .collect()
            }
        }
    }

    fn arm_groups(&self, cx: &Context<ArmsPage>) -> Vec<Group<ArmRow>> {
        let rows_in = |folder: Option<&Path>| arm_rows(&self.arms, &self.loops.files, folder);
        self.groups(rows_in, |row| table::is_from_a_repo(&row.place), cx)
    }

    fn loop_groups(&self, cx: &Context<ArmsPage>) -> Vec<Group<LoopRow>> {
        let rows_in = |folder: Option<&Path>| loop_rows(&self.loops.files, folder);
        self.groups(rows_in, |row| table::is_from_a_repo(&row.place), cx)
    }

    pub fn open_repos_menu(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) {
        let shown = self.shown(cx);
        let repos = self.repos(cx);
        let picked = repos
            .iter()
            .position(|repo| shown == Show::Repo(repo.folder.clone()));
        let (names, picks): (Vec<SharedString>, Vec<Pick>) = repos
            .into_iter()
            .map(|choice| {
                let name = name_of_repo(&choice.repo, cx);
                (SharedString::from(name), Pick::Show(choice.folder))
            })
            .unzip();
        let menu = cx.new(|cx| ChoiceMenu::new(names, picked, MenuKind::Plain, window, cx));
        self.open_menu(MenuOf::Repos, menu, picks, window, cx);
    }

    pub fn open_loops_menu(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) {
        let loops = self.loops_to_copy(cx);
        let copied = self.form.as_ref().and_then(|form| form.original.as_ref());
        let picked = loops.iter().position(|original| Some(original) == copied);
        let (names, picks): (Vec<SharedString>, Vec<Pick>) = loops
            .into_iter()
            .map(|original| {
                let name = tako_terminal::visible(&original.shown_name);
                (SharedString::from(name), Pick::CopyTheStagesOf(original))
            })
            .unzip();
        let menu = cx.new(|cx| {
            ChoiceMenu::new(names, picked, MenuKind::Plain, window, cx).with_width(MENU_WIDTH)
        });
        self.open_menu(MenuOf::Loops, menu, picks, window, cx);
    }

    pub fn open_off_menu(
        &mut self,
        arm: &str,
        folder: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        let rows = arm_rows(&self.arms, &self.loops.files, folder.as_deref());
        let row = rows.into_iter().find(|row| row.name == arm);
        let Some((row, read)) = row.and_then(|row| Some((row.clone(), row.read.ok()?))) else {
            return;
        };
        let places = self.places(folder.as_deref(), cx);
        let is_off_in = |place: &ArmOffPlace| read.off.contains(place);
        let picked: Vec<usize> = places
            .iter()
            .enumerate()
            .filter(|(_, (_, place))| is_off_in(place))
            .map(|(at, _)| at)
            .collect();
        let (names, picks): (Vec<SharedString>, Vec<Pick>) = places
            .into_iter()
            .map(|(name, place)| {
                let is_off = !is_off_in(&place);
                (SharedString::from(name), Pick::Turn { is_off, place })
            })
            .unzip();
        let heading = read.is_on().then(|| labels::turn_off(&row.shown_name));
        let menu = cx.new(|cx| {
            ChoiceMenu::new(names, picked, MenuKind::Plain, window, cx)
                .with_heading(heading)
                .with_width(MENU_WIDTH)
        });
        let of = MenuOf::Arm {
            name: arm.to_string(),
            folder,
        };
        self.open_menu(of, menu, picks, window, cx);
    }

    fn places(&self, folder: Option<&Path>, cx: &Context<ArmsPage>) -> Vec<(String, ArmOffPlace)> {
        let session = self.live_session(cx).map(|session| {
            let place = ArmOffPlace::Session { session };
            (labels::FOR_THIS_SESSION.to_string(), place)
        });
        let repo = folder.map(|folder| {
            let place = ArmOffPlace::Repo {
                folder: folder.to_path_buf(),
            };
            (in_repo(&self.name_of(folder, cx)), place)
        });
        let everywhere = (EVERYWHERE.to_string(), ArmOffPlace::You);
        session
            .into_iter()
            .chain(repo)
            .chain([everywhere])
            .collect()
    }

    fn open_menu(
        &mut self,
        of: MenuOf,
        view: Entity<ChoiceMenu>,
        picks: Vec<Pick>,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        let focus_before = window.focused(cx);
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| match event {
            MenuEvent::Picked(choice) => page.picked(*choice, window, cx),
            MenuEvent::Closed => page.close_menu(window, cx),
        });
        self.menu = Some(OpenMenu {
            of,
            picks,
            view,
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) {
        if let Some(menu) = self.menu.take() {
            if let Some(before) = &menu.focus_before {
                before.focus(window, cx);
            }
            cx.notify();
        }
    }

    fn picked(&mut self, choice: usize, window: &mut Window, cx: &mut Context<ArmsPage>) {
        let picked = self
            .menu
            .as_ref()
            .and_then(|menu| Some((menu.of.clone(), menu.picks.get(choice)?.clone())));
        self.close_menu(window, cx);
        match picked {
            Some((_, Pick::Show(folder))) => self.show(Show::Repo(folder), cx),
            Some((MenuOf::Arm { name, .. }, Pick::Turn { is_off, place })) => {
                let params = ArmSetOffParams {
                    name,
                    is_off,
                    place,
                };
                self.turn(params, cx)
            }
            Some((_, Pick::CopyTheStagesOf(original))) => self.copy_the_stages_of(original, cx),
            Some((_, Pick::DefaultLoop(name))) => self.set_the_default_loop(name, cx),
            Some((MenuOf::Repos | MenuOf::Loops | MenuOf::DefaultLoop, Pick::Turn { .. }))
            | None => {}
        }
    }

    fn turn(&mut self, params: ArmSetOffParams, cx: &mut Context<ArmsPage>) {
        self.trouble = None;
        let name = params.name.clone();
        let turning = self
            .connection
            .update(cx, |connection, cx| connection.set_arm_off(params, cx));
        self.turning = cx.spawn(async move |page, cx| {
            let turned = turning.await;
            page.update(cx, |page, cx| {
                match turned {
                    Ok(_) => page.read_again(cx),
                    Err(error) => {
                        let reason = labels::cant_turn(&error.to_string());
                        page.trouble = Some((DefinitionKind::Arm, name, reason));
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn ask_about(&self, error: &FileError, cx: &mut Context<ArmsPage>) {
        cx.emit(AskAnAgent {
            source: ErrorSource::File {
                path: error.path.clone(),
            },
            shown: ShownError {
                message: labels::cant_use(&error.path),
                output: labels::why_it_fails(error),
                at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: None,
        });
    }

    #[cfg(test)]
    pub fn name_the_new_file(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        if let Some(form) = &self.form {
            let name = name.to_string();
            form.name
                .update(cx, |field, cx| field.set_value(name, window, cx));
        }
    }

    #[cfg(test)]
    pub fn search_for(&mut self, text: &str, window: &mut Window, cx: &mut Context<ArmsPage>) {
        let text = text.to_string();
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
        cx.notify();
    }
}
