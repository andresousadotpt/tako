mod dial;
pub mod labels;
mod list;
mod menus;
mod nothing;
mod own;
mod panel;
mod server_rows;
mod servers;
mod trouble;
mod view;

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui::{App, AppContext, Context, Entity, EventEmitter, Subscription, Task, Window};
use gpui_component::input::{InputEvent, InputState};
use serde_json::Value;
use tako_protocol::ask::ErrorSource;
use tako_protocol::business_knowledge::KeptRules;
use tako_protocol::loop_file::LoopFile;
use tako_protocol::repo_settings::{
    LearningDial, RepoSetting, RepoSettingsList, RepoSettingsSetParams,
};
use tako_protocol::storage::{ListedRepo, RepoId};
use tako_protocol::{CallError, code};

use self::list::{RepoRow, Sort, Wanted};
use self::menus::OpenMenu;
use self::own::{EveryRepo, Kind, Own};
use self::servers::Servers;
use crate::arms_page::default_loop::AUTO;
use crate::connection::repo_settings::RepoDetails;
use crate::connection::{Connection, ConnectionEvent};
use crate::link_state::LinkState;
use crate::parts::repo_badge::name_of_repo;
use crate::session_view::AskAnAgent;

pub struct StartASession;

struct Details {
    repo: RepoId,
    folder: PathBuf,
    loops: Option<Vec<LoopFile>>,
    rules: Result<KeptRules, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AskedDetails {
    generation: u64,
    repo: RepoId,
    folder: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    Yours,
    TheRepos,
}

pub struct ReposPage {
    connection: Entity<Connection>,
    search: Entity<InputState>,
    counted: usize,
    sort: Sort,
    only: Option<LearningDial>,
    picked: Option<RepoId>,
    opened: bool,
    own: Option<EveryRepo>,
    changes: u64,
    not_saved: BTreeMap<(RepoId, Kind), String>,
    cant_list: Option<String>,
    ask_error: Option<(ErrorSource, String)>,
    details: Option<Details>,
    asked_list: Option<(u64, Vec<RepoId>)>,
    asked_details: Option<AskedDetails>,
    is_open: bool,
    menu: Option<OpenMenu>,
    servers: Servers,
    reading: Task<()>,
    reading_details: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<AskAnAgent> for ReposPage {}
impl EventEmitter<StartASession> for ReposPage {}

impl ReposPage {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) -> ReposPage {
        let search = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.observe_in(&connection, window, |page, _, window, cx| {
                page.count_the_repos(window, cx);
                page.read(cx);
                cx.notify();
            }),
            cx.subscribe(&connection, |page, _, event, cx| {
                if matches!(event, ConnectionEvent::DefinitionsChanged) && page.is_open {
                    page.read_again(cx);
                }
            }),
            cx.subscribe(&search, |page, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    page.look_again(cx);
                }
            }),
        ];
        ReposPage {
            connection,
            search,
            counted: 0,
            sort: Sort::Recent,
            only: None,
            picked: None,
            opened: false,
            own: None,
            changes: 0,
            not_saved: BTreeMap::new(),
            cant_list: None,
            ask_error: None,
            details: None,
            asked_list: None,
            asked_details: None,
            is_open: false,
            menu: None,
            servers: Servers::default(),
            reading: Task::ready(()),
            reading_details: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<ReposPage>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.asked_list = None;
        self.asked_details = None;
        self.load_the_card_again(cx);
        self.connection
            .update(cx, |connection, cx| connection.list_repos(cx));
        self.read(cx);
        cx.notify();
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.menu = None;
        self.not_saved.clear();
        self.opened = false;
        self.ask_error = None;
        self.servers.leave();
    }

    fn repos<'a>(&self, cx: &'a App) -> &'a [ListedRepo] {
        self.connection.read(cx).repos()
    }

    fn count_the_repos(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) {
        let repos = self.repos(cx).len();
        if self.counted != repos {
            self.counted = repos;
            let text = labels::search(repos);
            self.search
                .update(cx, |search, cx| search.set_placeholder(text, window, cx));
        }
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<ReposPage>,
    ) {
        self.ask_error = error;
        cx.notify();
    }

    fn rows(&self, cx: &App) -> Vec<RepoRow> {
        self.rows_with(self.only, cx)
    }

    fn rows_with(&self, dial: Option<LearningDial>, cx: &App) -> Vec<RepoRow> {
        let last_used = &self.connection.read(cx).known_folders().last_used;
        let rows = self.repos(cx).iter().map(|listed| RepoRow {
            repo: listed.repo.clone(),
            name: name_of_repo(&listed.repo, cx),
            last_used: listed
                .folders
                .iter()
                .filter_map(|folder| last_used.get(folder))
                .max()
                .copied(),
            folders: listed.folders.clone(),
            dial: self.dial_of(&listed.repo, cx),
        });
        let wanted = Wanted {
            query: self.query(cx),
            dial,
            sort: self.sort,
        };
        wanted.rows(rows.collect())
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    fn shown_in_the_panel<'a>(&self, rows: &'a [RepoRow]) -> Option<&'a RepoRow> {
        self.picked_in(rows).or(rows.first())
    }

    fn opened_in<'a>(&self, rows: &'a [RepoRow]) -> Option<&'a RepoRow> {
        self.picked_in(rows).filter(|_| self.opened)
    }

    fn picked_in<'a>(&self, rows: &'a [RepoRow]) -> Option<&'a RepoRow> {
        let picked = self.picked.as_ref()?;
        rows.iter().find(|row| row.repo == *picked)
    }

    fn pick(&mut self, repo: RepoId, cx: &mut Context<ReposPage>) {
        self.picked = Some(repo);
        self.opened = true;
        self.look_again(cx);
    }

    fn back_to_all_repos(&mut self, cx: &mut Context<ReposPage>) {
        self.opened = false;
        cx.notify();
    }

    fn clear_the_search(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) {
        self.search.update(cx, |search, cx| {
            search.set_value("", window, cx);
            search.focus(window, cx);
        });
        self.look_again(cx);
    }

    fn clear_the_filter(&mut self, cx: &mut Context<ReposPage>) {
        self.only = None;
        self.look_again(cx);
    }

    fn look_again(&mut self, cx: &mut Context<ReposPage>) {
        self.read(cx);
        cx.notify();
    }

    fn own_value(&self, repo: &RepoId, kind: Kind) -> Value {
        let own = self.own.as_ref();
        own.map(|own| own.value(repo, kind)).unwrap_or_default()
    }

    fn your_value(&self, kind: Kind, cx: &App) -> Value {
        let key = vec![kind.key().to_string()];
        let value = self.connection.read(cx).setting(&key);
        value.cloned().unwrap_or_default()
    }

    fn dial_of(&self, repo: &RepoId, cx: &App) -> Option<LearningDial> {
        self.own.as_ref()?.of(repo)?;
        Some(Own::read(&self.own_value(repo, Kind::Dial)).or(self.your_dial(cx)))
    }

    fn your_loop(&self, cx: &App) -> String {
        Own::read(&self.your_value(Kind::Loop, cx)).or(AUTO.to_string())
    }

    fn loop_of(&self, repo: &RepoId, cx: &App) -> String {
        Own::read(&self.own_value(repo, Kind::Loop)).or(self.your_loop(cx))
    }

    fn can_save(&self, repo: &RepoId) -> bool {
        let own = self.own.as_ref().and_then(|own| own.of(repo));
        own.is_some_and(|own| own.error.is_none())
    }

    fn readable_dial_of(&self, repo: &RepoId, cx: &App) -> Option<LearningDial> {
        let is_readable = !self.is_unreadable(repo, Kind::Dial);
        self.dial_of(repo, cx).filter(|_| is_readable)
    }

    fn whose(&self, repo: &RepoId, kind: Kind) -> Option<Whose> {
        if !self.can_save(repo) || self.is_unreadable(repo, kind) {
            return None;
        }
        Some(match self.own_value(repo, kind) {
            Value::Null => Whose::Yours,
            _ => Whose::TheRepos,
        })
    }

    fn your_dial(&self, cx: &App) -> LearningDial {
        Own::read(&self.your_value(Kind::Dial, cx)).or(LearningDial::default())
    }

    fn use_mine(&mut self, repo: RepoId, kind: Kind, cx: &mut Context<ReposPage>) {
        let nothing = match kind {
            Kind::Dial => RepoSetting::LearningDial(None),
            Kind::Loop => RepoSetting::DefaultLoop(None),
        };
        self.save(repo, nothing, cx);
    }

    fn set_the_dial(&mut self, repo: RepoId, dial: LearningDial, cx: &mut Context<ReposPage>) {
        if self.readable_dial_of(&repo, cx) != Some(dial) {
            self.save(repo, RepoSetting::LearningDial(Some(dial)), cx);
        }
    }

    fn set_the_loop(&mut self, repo: RepoId, name: String, cx: &mut Context<ReposPage>) {
        if self.is_unreadable(&repo, Kind::Loop) || self.loop_of(&repo, cx) != name {
            self.save(repo, RepoSetting::DefaultLoop(Some(name)), cx);
        }
    }

    fn is_unreadable(&self, repo: &RepoId, kind: Kind) -> bool {
        self.unreadable(repo, kind).is_some()
    }

    fn unreadable(&self, repo: &RepoId, kind: Kind) -> Option<Value> {
        let value = self.own_value(repo, kind);
        let is_unreadable = match kind {
            Kind::Dial => matches!(Own::<LearningDial>::read(&value), Own::CantRead(_)),
            Kind::Loop => matches!(Own::<String>::read(&value), Own::CantRead(_)),
        };
        is_unreadable.then_some(value)
    }

    fn save(&mut self, repo: RepoId, setting: RepoSetting, cx: &mut Context<ReposPage>) {
        let kind = Kind::of(&setting);
        let shown = self.own_value(&repo, kind);
        self.changes += 1;
        self.not_saved.remove(&(repo.clone(), kind));
        if let Some(own) = &mut self.own {
            own.put(&repo, &setting);
        }
        let params = RepoSettingsSetParams {
            repo: repo.clone(),
            setting,
            shown,
        };
        let saving = self
            .connection
            .update(cx, |connection, cx| connection.set_repo_setting(params, cx));
        cx.spawn(async move |page, cx| {
            if let Err(error) = saving.await {
                page.update(cx, |page, cx| page.wasnt_saved((repo, kind), &error, cx))
                    .ok();
            }
        })
        .detach();
        self.look_again(cx);
    }

    fn wasnt_saved(&mut self, of: (RepoId, Kind), error: &CallError, cx: &mut Context<ReposPage>) {
        let changed_in_the_file =
            matches!(error, CallError::Rpc(error) if error.code == code::SETTINGS_CONFLICT);
        if !changed_in_the_file {
            self.not_saved.insert(of, error.to_string());
        }
        self.read_the_list(cx);
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<ReposPage>) {
        let connection = self.connection.read(cx);
        if !self.is_open || connection.state() != LinkState::Connected {
            return;
        }
        let repos = connection.repos().iter();
        let asked = (
            connection.generation(),
            repos.map(|listed| listed.repo.clone()).collect(),
        );
        if self.asked_list.as_ref() != Some(&asked) {
            self.asked_list = Some(asked);
            self.read_the_list(cx);
        }
        let details = self.details_to_ask(cx);
        if details.is_some() && self.asked_details != details {
            self.asked_details = details;
            self.read_the_details(cx);
        }
    }

    fn read_again(&mut self, cx: &mut Context<ReposPage>) {
        self.read_the_list(cx);
        self.read_the_details(cx);
    }

    fn read_the_list(&mut self, cx: &mut Context<ReposPage>) {
        let changes = self.changes;
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_repo_settings(cx));
        self.reading = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| {
                if page.changes == changes {
                    page.listed(listed, cx);
                } else {
                    page.read_the_list(cx);
                }
            })
            .ok();
        });
    }

    fn listed(&mut self, listed: Result<RepoSettingsList, CallError>, cx: &mut Context<ReposPage>) {
        match listed {
            Ok(list) => {
                self.own = Some(EveryRepo::from(list));
                self.cant_list = None;
            }
            Err(CallError::Closed) => {}
            Err(error) => self.cant_list = Some(error.to_string()),
        }
        self.look_again(cx);
    }

    fn details_to_ask(&self, cx: &App) -> Option<AskedDetails> {
        let rows = self.rows(cx);
        let row = self.shown_in_the_panel(&rows)?;
        let connection = self.connection.read(cx);
        let last_used = &connection.known_folders().last_used;
        let newest_first = |folder: &&PathBuf| Reverse(last_used.get(*folder).copied());
        Some(AskedDetails {
            generation: connection.generation(),
            repo: row.repo.clone(),
            folder: row.folders.iter().min_by_key(newest_first)?.clone(),
        })
    }

    fn read_the_details(&mut self, cx: &mut Context<ReposPage>) {
        let Some(asked) = self.asked_details.clone() else {
            return;
        };
        let (repo, folder) = (asked.repo.clone(), asked.folder.clone());
        let reading = self.connection.update(cx, |connection, cx| {
            connection.repo_details(repo, folder, cx)
        });
        self.read_the_servers(cx);
        self.reading_details = cx.spawn(async move |page, cx| {
            let Ok(read) = reading.await else {
                return;
            };
            page.update(cx, |page, cx| {
                page.details = Some(Details::new(asked, read));
                cx.notify();
            })
            .ok();
        });
    }

    fn details_of(&self, repo: &RepoId) -> Option<&Details> {
        self.details.as_ref().filter(|own| own.repo == *repo)
    }

    #[cfg(test)]
    fn search_for(&mut self, text: &str, window: &mut Window, cx: &mut Context<ReposPage>) {
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
        self.look_again(cx);
    }

    #[cfg(test)]
    pub fn do_in_a_preview(
        &mut self,
        does: &str,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        use tako_protocol::language_server::{Language, RunIn};

        use self::servers::ServerPick;
        use crate::editor::language_server::form::ShowsAForm;
        use crate::editor::language_server::labels::About;

        match does {
            "dial menu" => self.open_the_dial_menu(window, cx),
            "open a repo" => {
                let repo = self.rows(cx).swap_remove(0).repo;
                self.pick(repo, cx);
            }
            "only learn" => {
                self.only = Some(LearningDial::Learn);
                self.search_for("sync", window, cx);
            }
            "search with no match" => self.search_for("sinc", window, cx),
            "pick learn" => {
                let repo = self.rows(cx).swap_remove(0).repo;
                self.set_the_dial(repo, LearningDial::Learn, cx);
            }
            "code menu" => {
                self.open_a_server_menu(Language::Rust, About::ItsOwnCode, window, cx);
            }
            "run rust everywhere" => {
                let repo = self.rows(cx).swap_remove(0).repo;
                let pick = ServerPick {
                    repo,
                    language: Language::Rust,
                    about: About::WhereItRuns,
                    answer: RunIn::Everywhere,
                };
                self.pick_for_a_server(pick, window, cx);
            }
            "program files" => self.show_the_program_files(Language::Rust, window, cx),
            "save the card" => self.send_the_choice(window, cx),
            _ => panic!("the Repos page can't do {does}"),
        }
    }
}

impl Details {
    fn new(asked: AskedDetails, read: RepoDetails) -> Details {
        let loops = read
            .loops
            .inspect_err(|error| tracing::warn!(%error, "can't list a repo's loops"));
        Details {
            repo: asked.repo,
            folder: asked.folder,
            loops: loops.ok().map(|loops| loops.files),
            rules: read.rules.map_err(|error| error.to_string()),
        }
    }
}
