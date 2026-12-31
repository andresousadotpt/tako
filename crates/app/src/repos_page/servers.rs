use std::collections::{BTreeMap, BTreeSet};

use gpui::{Context, FocusHandle, Task, Window};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::language_server::{
    Language, LanguageServerChoicesInARepo, LanguageServerChooseInARepoParams, RunIn,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;
use tako_protocol::{CallError, code};

use super::ReposPage;
use crate::connection::repo_settings::ServerInARepo;
use crate::editor::language_server::choice::{Answers, Choice};
use crate::editor::language_server::form::{Form, Kind, ShowsAForm};
use crate::editor::language_server::labels::{About, Here};
use crate::labels::in_your_time;
use crate::parts::repo_badge::name_of_repo;
use crate::session_view::AskAnAgent;

type Of = (RepoId, Language);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ServerPick {
    pub repo: RepoId,
    pub language: Language,
    pub about: About,
    pub answer: RunIn,
}

pub(super) struct Server {
    pub choice: Choice,
    pub accepted_files: usize,
}

struct Shown {
    repo: RepoId,
    servers: BTreeMap<Language, Result<Server, String>>,
}

struct Card {
    repo: RepoId,
    form: Form,
    focus_before: Option<FocusHandle>,
    is_back: bool,
}

#[derive(Default)]
pub(super) struct Servers {
    shown: Option<Shown>,
    card: Option<Card>,
    not_saved: BTreeMap<Of, String>,
    saves: u64,
    saving: BTreeSet<Of>,
    reading: Option<Task<()>>,
}

impl Server {
    fn new(read: LanguageServerChoicesInARepo) -> Option<Server> {
        let choices = read.choices.filter(|choices| choices.run_in.is_some())?;
        Some(Server {
            choice: Choice::new(choices, Here::ReposPage),
            accepted_files: read.accepted_files as usize,
        })
    }

    fn has_every_file_accepted(&self) -> bool {
        self.accepted_files == self.choice.choices.program_files.len()
    }

    fn needs_a_review(&self, picked: &Choice) -> bool {
        let is_off = picked.run_in == RunIn::Off;
        let can_save = self.has_every_file_accepted()
            && picked.nothing_keeps_it_off()
            && picked.why_it_stays_off().is_none();
        !is_off && !can_save
    }
}

impl Servers {
    pub fn leave(&mut self) {
        self.not_saved.clear();
        self.card = self.card.take().filter(|card| card.form.keeps_answers);
        if let Some(card) = &mut self.card {
            card.form.save_error = None;
            card.focus_before = None;
            card.is_back = true;
        }
    }

    pub fn of(&self, repo: &RepoId) -> impl Iterator<Item = (Language, &Result<Server, String>)> {
        let shown = self.shown.as_ref().filter(|shown| shown.repo == *repo);
        Language::ALL.into_iter().filter_map(move |language| {
            let server = shown?.servers.get(&language)?;
            Some((language, server))
        })
    }

    pub fn why_not_saved(&self, repo: &RepoId, language: Language) -> Option<&String> {
        self.not_saved.get(&(repo.clone(), language))
    }

    pub fn is_saving(&self, repo: &RepoId, language: Language) -> bool {
        self.saving.contains(&(repo.clone(), language))
    }

    pub fn form(&self) -> Option<&Form> {
        self.card.as_ref().map(|card| &card.form)
    }

    fn server_mut(&mut self, (repo, language): &Of) -> Option<&mut Server> {
        let shown = self.shown.as_mut().filter(|shown| shown.repo == *repo)?;
        shown.servers.get_mut(language)?.as_mut().ok()
    }
}

impl ReposPage {
    pub(super) fn saved_choice(&self, language: Language) -> Option<(RepoId, Choice)> {
        let shown = self.servers.shown.as_ref()?;
        let server = shown.servers.get(&language)?.as_ref().ok()?;
        Some((shown.repo.clone(), server.choice.clone()))
    }

    pub(super) fn read_the_servers(&mut self, cx: &mut Context<ReposPage>) {
        let Some(asked) = self.asked_details.clone() else {
            return;
        };
        let repo = asked.repo;
        let saves = self.servers.saves;
        let reading = self.connection.update(cx, |connection, cx| {
            connection.language_servers_in_a_repo(repo.clone(), cx)
        });
        self.servers.reading = Some(cx.spawn(async move |page, cx| {
            let Ok(read) = reading.await else {
                return;
            };
            page.update(cx, |page, cx| {
                if page.servers.saves == saves {
                    page.servers.shown = Some(Shown::new(repo, read));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(super) fn pick_for_a_server(
        &mut self,
        pick: ServerPick,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        let of = (pick.repo, pick.language);
        if self.servers.saving.contains(&of) {
            return;
        }
        let Some(server) = self.servers.server_mut(&of) else {
            return;
        };
        let mut picked = server.choice.clone();
        match pick.about {
            About::WhereItRuns => picked.pick_where_it_runs(pick.answer),
            About::ItsOwnCode => picked.pick_the_repos_code(pick.answer),
        }
        let needs_a_review = server.needs_a_review(&picked);
        if picked.answers() == server.choice.answers() && !needs_a_review {
            return;
        }
        if needs_a_review {
            self.open_the_card(&of.0, picked, window, cx);
            return;
        }
        server.choice = picked.clone();
        self.save_the_answers(of, picked, window, cx);
    }

    fn save_the_answers(
        &mut self,
        of: Of,
        picked: Choice,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        self.servers.not_saved.remove(&of);
        self.servers.saving.insert(of.clone());
        let choosing = self.choose(&of, &picked, cx);
        cx.spawn_in(window, async move |page, cx| {
            let chosen = choosing.await;
            page.update_in(cx, |page, window, cx| {
                page.servers.saving.remove(&of);
                let shows_a_card = page.servers.card.is_some();
                match chosen {
                    Ok(_) => {}
                    Err(_) if !page.is_open => {}
                    Err(error) if has_code(&error, code::SETTINGS_CONFLICT) => {}
                    Err(error) if has_code(&error, code::TRUST_CHANGED) && !shows_a_card => {
                        page.open_the_card(&of.0, picked, window, cx);
                        page.load_the_card_again(cx);
                    }
                    Err(error) => {
                        page.servers.not_saved.insert(of, error.to_string());
                    }
                }
                page.read_the_servers(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn choose(
        &mut self,
        (repo, language): &Of,
        picked: &Choice,
        cx: &mut Context<ReposPage>,
    ) -> Task<Result<Empty, CallError>> {
        self.servers.saves += 1;
        let Answers { run_in, repo_code } = picked.answers();
        let params = LanguageServerChooseInARepoParams {
            repo: repo.clone(),
            language: *language,
            run_in,
            repo_code,
            digest: picked.choices.digest.clone(),
            shown_run_in: picked.choices.run_in.unwrap_or_default(),
            shown_repo_code: picked.choices.repo_code.unwrap_or_default(),
        };
        self.connection.update(cx, |connection, cx| {
            connection.choose_language_server_in_a_repo(params, cx)
        })
    }

    pub(super) fn show_the_program_files(
        &mut self,
        language: Language,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        if let Some((repo, choice)) = self.saved_choice(language) {
            self.open_the_card(&repo, choice, window, cx);
        }
    }

    fn open_the_card(
        &mut self,
        repo: &RepoId,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        let focus_before = window.focused(cx);
        let name = name_of_repo(repo, cx);
        let form = Form::new(name.into(), choice, Kind::Choice, cx.focus_handle());
        form.focus.focus(window, cx);
        self.servers.card = Some(Card {
            repo: repo.clone(),
            form,
            focus_before,
            is_back: false,
        });
        cx.notify();
    }

    pub(super) fn focus_a_card_you_came_back_to(
        &mut self,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        let card = self.servers.card.as_mut();
        if let Some(card) = card.filter(|card| card.is_back) {
            card.is_back = false;
            card.form.focus.focus(window, cx);
        }
    }

    pub(super) fn load_the_card_again(&mut self, cx: &mut Context<ReposPage>) {
        let Some(card) = self.servers.card.as_mut() else {
            return;
        };
        card.form.is_sending = true;
        let (repo, language) = card.of();
        let reading = self.connection.update(cx, |connection, cx| {
            connection.language_servers_in_a_repo(repo.clone(), cx)
        });
        cx.spawn(async move |page, cx| {
            let read = reading.await.and_then(|servers| {
                let of_this = |server: &ServerInARepo| server.language == language;
                let server = servers.into_iter().find(of_this);
                server.map_or(Err(CallError::Closed), |server| server.read)
            });
            page.update(cx, |page, cx| {
                let card = page.servers.card.as_mut();
                let Some(card) = card.filter(|card| card.of() == (repo, language)) else {
                    return;
                };
                match read.map(|read| read.choices) {
                    Ok(Some(choices)) => card.form.read_again(Ok(choices)),
                    Ok(None) => page.servers.card = None,
                    Err(error) => card.form.read_again(Err(error.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn the_card_was_answered(
        &mut self,
        of: &Of,
        chosen: Result<Empty, CallError>,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        self.read_the_servers(cx);
        let card = self.servers.card.as_mut();
        let Some(card) = card.filter(|card| card.of() == *of) else {
            return;
        };
        match chosen {
            Ok(_) => {
                self.servers.not_saved.remove(of);
                self.close_the_form(window, cx);
            }
            Err(error)
                if has_code(&error, code::TRUST_CHANGED)
                    || has_code(&error, code::SETTINGS_CONFLICT) =>
            {
                self.load_the_card_again(cx);
            }
            Err(error) => {
                card.form.wasnt_sent(error.to_string());
                cx.notify();
            }
        }
    }

    pub(super) fn why_you_cant_ask(&self) -> Option<String> {
        let form = self.servers.form()?;
        let (source, why) = self.ask_error.as_ref()?;
        let is_ours = *source == ErrorSource::RepoSettings && form.has_failed_save();
        is_ours.then(|| why.clone())
    }

    #[cfg(test)]
    pub(super) fn run_rust(
        &mut self,
        answer: RunIn,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        let repo = self.rows(cx).swap_remove(0).repo;
        let pick = ServerPick {
            repo,
            language: Language::Rust,
            about: About::WhereItRuns,
            answer,
        };
        self.pick_for_a_server(pick, window, cx);
    }

    #[cfg(test)]
    pub fn card_title(&self) -> Option<String> {
        self.servers.form().map(Form::title)
    }
}

impl ShowsAForm for ReposPage {
    fn form(&mut self) -> Option<&mut Form> {
        self.servers.card.as_mut().map(|card| &mut card.form)
    }

    fn send_the_choice(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) {
        let card = self.servers.card.as_mut();
        let Some(card) = card.filter(|card| !card.form.is_sending) else {
            return;
        };
        card.form.starts_to_send();
        let (of, choice) = (card.of(), card.form.choice.clone());
        let choosing = self.choose(&of, &choice, cx);
        cx.spawn_in(window, async move |page, cx| {
            let chosen = choosing.await;
            page.update_in(cx, |page, window, cx| {
                page.the_card_was_answered(&of, chosen, window, cx)
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn close_the_form(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) {
        if let Some(card) = self.servers.card.take() {
            if let Some(before) = card.focus_before {
                before.focus(window, cx);
            }
            cx.notify();
        }
    }

    fn ask_an_agent_about_the_failed_save(&mut self, cx: &mut Context<ReposPage>) {
        let Some(form) = self.form() else {
            return;
        };
        let Some(message) = form.why_not_saved() else {
            return;
        };
        form.keeps_answers = true;
        cx.emit(AskAnAgent {
            source: ErrorSource::RepoSettings,
            shown: ShownError {
                message,
                output: String::new(),
                at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: None,
        });
    }
}

impl Card {
    fn of(&self) -> Of {
        (self.repo.clone(), self.form.choice.choices.language)
    }
}

impl Shown {
    fn new(repo: RepoId, read: Vec<ServerInARepo>) -> Shown {
        let servers = read.into_iter().filter_map(|server| {
            let shown = match server.read {
                Ok(read) => Ok(Server::new(read)?),
                Err(error) => Err(error.to_string()),
            };
            Some((server.language, shown))
        });
        Shown {
            repo,
            servers: servers.collect(),
        }
    }
}

fn has_code(error: &CallError, code: i32) -> bool {
    matches!(error, CallError::Rpc(error) if error.code == code)
}
