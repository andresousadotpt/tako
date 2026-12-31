mod area;
mod graph;
mod head;
mod menus;
pub mod repo_map;
mod trouble;
mod view;

use std::path::PathBuf;

use gpui::{App, Context, Entity, EventEmitter, FocusHandle, Subscription, Task, Window};
use tako_protocol::CallError;
use tako_protocol::ask::ErrorSource;
use tako_protocol::learner::RepoOnTheMap;
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use self::area::PickedArea;
use self::graph::Graph;
use self::menus::OpenMenu;
use self::repo_map::RepoMap;
use crate::connection::{Connection, ConnectionEvent};
use crate::labels::brain_map as labels;
use crate::link_state::LinkState;
use crate::parts::repo_badge::name_of_repo;
use crate::session_view::AskAnAgent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrainMapEvent {
    StartWith { folder: PathBuf, prompt: String },
    OpenInTheEditor { repo: RepoId, path: String },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Graph,
    RepoMap,
}

pub(crate) enum Part<T> {
    NotRead,
    Read(T),
    Failed(String),
}

impl<T> Part<T> {
    pub fn read(&self) -> Option<&T> {
        match self {
            Part::Read(read) => Some(read),
            Part::NotRead | Part::Failed(_) => None,
        }
    }
}

pub struct BrainMap {
    connection: Entity<Connection>,
    view: View,
    repos: Part<Vec<RepoOnTheMap>>,
    repo: Option<RepoId>,
    menu: Option<OpenMenu>,
    map: RepoMap,
    graph: Graph,
    area: PickedArea,
    ask_error: Option<(ErrorSource, String)>,
    is_open: bool,
    read_for: Option<u64>,
    listing: Task<()>,
    focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<BrainMapEvent> for BrainMap {}
impl EventEmitter<AskAnAgent> for BrainMap {}

impl BrainMap {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<BrainMap>,
    ) -> BrainMap {
        let subscriptions = [
            cx.observe(&connection, |page, _, cx| page.read(cx)),
            cx.subscribe(&connection, |page, _, event, cx| {
                if page.is_open && matches!(event, ConnectionEvent::LearnerChanged) {
                    page.read_again(cx);
                }
            }),
        ];
        BrainMap {
            connection,
            view: View::default(),
            repos: Part::NotRead,
            repo: None,
            menu: None,
            map: RepoMap::new(window, cx),
            graph: Graph::new(window, cx),
            area: PickedArea::none(),
            ask_error: None,
            is_open: false,
            read_for: None,
            listing: Task::ready(()),
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<BrainMap>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.read_for = None;
        self.read(cx);
        cx.notify();
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.menu = None;
        self.ask_error = None;
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<BrainMap>,
    ) {
        let is_ours = |source: &ErrorSource| matches!(source, ErrorSource::BrainMap { .. });
        self.ask_error = error.filter(|(source, _)| is_ours(source));
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<BrainMap>) {
        let connection = self.connection.read(cx);
        if !self.is_open || connection.state() != LinkState::Connected {
            return;
        }
        let generation = Some(connection.generation());
        if self.read_for != generation {
            self.read_for = generation;
            self.connection
                .update(cx, |connection, cx| connection.list_repos(cx));
            self.read_again(cx);
        }
    }

    fn read_again(&mut self, cx: &mut Context<BrainMap>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.learner_repos(cx));
        self.listing = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| {
                match listed {
                    Ok(listed) => page.repos = Part::Read(listed.repos),
                    Err(CallError::Closed) => return,
                    Err(error) => page.repos = Part::Failed(error.to_string()),
                }
                page.read_what_is_shown(cx);
                cx.notify();
            })
            .ok();
        });
    }

    fn read_what_is_shown(&mut self, cx: &mut Context<BrainMap>) {
        match self.view {
            View::Graph => self.read_the_graph(cx),
            View::RepoMap => self.read_the_map(cx),
        }
    }

    fn take_the_keys(&self, window: &mut Window, cx: &mut Context<BrainMap>) {
        if !self.focus.contains_focused(window, cx) {
            self.focus.focus(window, cx);
        }
    }

    fn pick_nothing(&mut self, cx: &mut Context<BrainMap>) {
        self.area.picked = None;
        self.graph.picked = None;
        cx.notify();
    }

    pub fn show_the(&mut self, view: View, cx: &mut Context<BrainMap>) {
        if self.view != view {
            self.view = view;
            self.graph.stop_the_replay();
            self.pick_nothing(cx);
            self.read_what_is_shown(cx);
            cx.notify();
        }
    }

    fn pick_the_repo(&mut self, repo: Option<RepoId>, cx: &mut Context<BrainMap>) {
        if self.repo != repo {
            self.repo = repo;
            self.map.start_at_the_top();
            self.graph.start_over();
            self.area.picked = None;
            self.read_what_is_shown(cx);
            cx.notify();
        }
    }

    fn shown_repo(&self) -> Option<&RepoId> {
        match self.view {
            View::Graph => self.repo.as_ref(),
            View::RepoMap => self.repo_on_the_map(),
        }
    }

    fn repo_on_the_map(&self) -> Option<&RepoId> {
        let newest = || self.repos.read()?.first().map(|own| &own.repo);
        self.repo.as_ref().or_else(newest)
    }

    pub fn tour_of(&self, repo: &RepoId, path: &str, cx: &App) -> Option<BrainMapEvent> {
        let place = labels::path_in_repo(&visible(path), &name_of_repo(repo, cx));
        Some(BrainMapEvent::StartWith {
            folder: self.folder_of(repo, cx)?,
            prompt: labels::ask_for_a_tour(&place),
        })
    }

    fn folder_of(&self, repo: &RepoId, cx: &App) -> Option<PathBuf> {
        let mut listed = self.connection.read(cx).repos().iter();
        let listed = listed.find(|listed| listed.repo == *repo)?;
        listed.folders.first().cloned()
    }
}
