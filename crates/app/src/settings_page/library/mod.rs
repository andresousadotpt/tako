use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, EventEmitter, PathPromptOptions, Subscription, Task, Window,
};
use gpui_component::input::{InputEvent, InputState};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::index::{CodeHit, CodeSearchResult, IndexProgress, RootState, RootStatus};
use tako_protocol::storage::KeyPath;

use crate::connection::settings::KNOWLEDGE_LIBRARY;
use crate::connection::{Connection, ConnectionEvent};
use crate::labels::{home_path, in_your_time};
use crate::session_view::AskAnAgent;
use crate::settings_page::labels::library as labels;
use crate::settings_page::library::folders::{Linked, TooBig};
use crate::settings_page::library::meaning::meaning_key;

mod folders;
mod meaning;
mod view;

const AFTER_YOUR_LAST_KEY: Duration = Duration::from_millis(150);
const MOST_HITS: u32 = 60;
const MOST_FILES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
enum CantLink {
    TooBig { folder: String, why: TooBig },
    NoPicker(String),
}

struct Found {
    query: String,
    files: Result<Vec<CodeHit>, String>,
    by_meaning: Vec<CodeHit>,
}

impl Found {
    fn new(query: &str, found: Result<CodeSearchResult, String>) -> Found {
        let mut by_meaning = Vec::new();
        let files = found.map(|found| {
            let hits = found.hits.into_iter();
            let (meaning, mut words): (Vec<_>, Vec<_>) = hits.partition(|hit| hit.by_meaning);
            words.retain(|hit| meaning.iter().all(|found| found.path != hit.path));
            by_meaning = meaning;
            best_of_each_file(words)
        });
        Found {
            query: query.to_string(),
            files,
            by_meaning,
        }
    }
}

pub struct KnowledgeLibrary {
    connection: Entity<Connection>,
    search: Entity<InputState>,
    written: Vec<PathBuf>,
    written_by_meaning: Vec<PathBuf>,
    linked: Vec<Linked>,
    by_meaning: Vec<Linked>,
    statuses: Vec<RootStatus>,
    cant_link: Option<CantLink>,
    found: Option<Found>,
    ask_error: Option<String>,
    under_the_mouse: Option<PathBuf>,
    is_open: bool,
    reading: Task<()>,
    asking: Task<()>,
    searching: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<AskAnAgent> for KnowledgeLibrary {}

impl KnowledgeLibrary {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<KnowledgeLibrary>,
    ) -> KnowledgeLibrary {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH_YOUR_LIBRARY));
        let subscriptions = [
            cx.observe(&connection, |library, _, cx| library.read_the_list(cx)),
            cx.subscribe(&connection, |library, _, event, cx| {
                if let ConnectionEvent::IndexProgress(progress) = event {
                    library.note_progress(progress, cx);
                }
            }),
            cx.subscribe(&search, |library, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    library.search(cx);
                }
            }),
        ];
        KnowledgeLibrary {
            connection,
            search,
            written: Vec::new(),
            written_by_meaning: Vec::new(),
            linked: Vec::new(),
            by_meaning: Vec::new(),
            statuses: Vec::new(),
            cant_link: None,
            found: None,
            ask_error: None,
            under_the_mouse: None,
            is_open: false,
            reading: Task::ready(()),
            asking: Task::ready(()),
            searching: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<KnowledgeLibrary>) {
        if !self.is_open {
            self.is_open = true;
            self.read_the_list(cx);
            self.ask_for_the_statuses(cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<KnowledgeLibrary>) {
        self.is_open = false;
        self.cant_link = None;
        self.ask_error = None;
        self.under_the_mouse = None;
        cx.notify();
    }

    pub fn set_ask_error(&mut self, error: Option<String>, cx: &mut Context<KnowledgeLibrary>) {
        self.ask_error = error;
        cx.notify();
    }

    fn note_the_mouse(
        &mut self,
        written: &Path,
        is_over: bool,
        cx: &mut Context<KnowledgeLibrary>,
    ) {
        if is_over {
            self.under_the_mouse = Some(written.to_path_buf());
        } else if self.under_the_mouse.as_deref() == Some(written) {
            self.under_the_mouse = None;
        }
        cx.notify();
    }

    fn read_the_list(&mut self, cx: &mut Context<KnowledgeLibrary>) {
        if !self.is_open {
            return;
        }
        let written = folders::written_in(self.connection.read(cx).setting(&library_key()));
        let by_meaning = folders::written_in(self.connection.read(cx).setting(&meaning_key()));
        if written != self.written || by_meaning != self.written_by_meaning {
            self.written.clone_from(&written);
            self.written_by_meaning.clone_from(&by_meaning);
            let reading = cx.background_spawn(async move {
                let home = env::home_dir();
                let read = |written| folders::read(written, home.as_deref());
                (read(written), read(by_meaning))
            });
            self.reading = cx.spawn(async move |library, cx| {
                let (linked, by_meaning) = reading.await;
                library
                    .update(cx, |library, cx| {
                        library.linked = linked;
                        library.by_meaning = by_meaning;
                        cx.notify();
                    })
                    .ok();
            });
        }
        cx.notify();
    }

    fn ask_for_the_statuses(&mut self, cx: &mut Context<KnowledgeLibrary>) {
        let looking = self
            .connection
            .update(cx, |connection, cx| connection.index_status(cx));
        self.asking = cx.spawn(async move |library, cx| {
            let Ok(status) = looking.await else {
                return;
            };
            library
                .update(cx, |library, cx| {
                    library.statuses = status.roots;
                    cx.notify();
                })
                .ok();
        });
    }

    fn note_progress(&mut self, progress: &IndexProgress, cx: &mut Context<KnowledgeLibrary>) {
        if !self.is_open {
            return;
        }
        let known = self
            .statuses
            .iter_mut()
            .find(|status| status.root == progress.root);
        match known {
            Some(status) if progress.state != RootState::Stopped => {
                status.files = progress.files;
                status.total = progress.total;
                status.state = progress.state;
                status.error = None;
                status.meaning = progress.meaning.clone();
                cx.notify();
            }
            _ => self.ask_for_the_statuses(cx),
        }
    }

    fn status_of(&self, folder: &Linked) -> Option<&RootStatus> {
        self.statuses
            .iter()
            .find(|status| status.root == folder.path)
    }

    fn stopped(&self) -> Vec<(&Linked, &str)> {
        self.linked
            .iter()
            .filter_map(|folder| {
                let status = self.status_of(folder)?;
                let why = status.error.as_deref().unwrap_or_default();
                (status.state == RootState::Stopped).then_some((folder, why))
            })
            .collect()
    }

    fn still_indexing(&self) -> Vec<&str> {
        let is_indexing = |folder: &&Linked| {
            self.status_of(folder)
                .is_none_or(|status| status.state == RootState::Indexing)
        };
        self.linked
            .iter()
            .filter(is_indexing)
            .map(|folder| folder.name.as_str())
            .collect()
    }

    fn pick_folders(&mut self, cx: &mut Context<KnowledgeLibrary>) {
        self.cant_link = None;
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some(labels::LINK_PROMPT.into()),
        });
        cx.spawn(async move |library, cx| {
            let picked = match picking.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Err(error)) => {
                    let error = CantLink::NoPicker(error.to_string());
                    library
                        .update(cx, |library, cx| {
                            library.cant_link = Some(error);
                            cx.notify();
                        })
                        .ok();
                    return;
                }
                Ok(Ok(None)) | Err(_) => return,
            };
            let picked = cx
                .background_spawn(
                    async move { picked.iter().map(|path| folders::real(path)).collect() },
                )
                .await;
            library
                .update(cx, |library, cx| library.link(picked, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn link(&mut self, picked: Vec<PathBuf>, cx: &mut Context<KnowledgeLibrary>) {
        let home = env::home_dir();
        let mut added: Vec<PathBuf> = Vec::new();
        for path in picked {
            if let Some(why) = folders::too_big(&path, home.as_deref()) {
                let folder = home_path(&path, home.as_deref());
                self.cant_link = Some(CantLink::TooBig { folder, why });
            } else if folders::holds(&self.linked, &path).is_none()
                && !added.iter().any(|folder| path.starts_with(folder))
            {
                added.push(path);
            }
        }
        if !added.is_empty() {
            let mut list = self.list(cx);
            list.extend(added.iter().map(|path| json!(path)));
            self.save(list, cx);
        }
        cx.notify();
    }

    fn unlink(&mut self, written: &Path, cx: &mut Context<KnowledgeLibrary>) {
        let mut list = self.list(cx);
        list.retain(|folder| folder.as_str().map(Path::new) != Some(written));
        self.save(list, cx);
        let linked = self.linked.iter().find(|folder| folder.written == written);
        if let Some(folder) = linked.cloned() {
            self.turn_off(&folder, cx);
        }
    }

    fn list(&self, cx: &Context<KnowledgeLibrary>) -> Vec<Value> {
        let setting = self.connection.read(cx).setting(&library_key());
        setting
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    fn save(&self, list: Vec<Value>, cx: &mut Context<KnowledgeLibrary>) {
        self.connection.update(cx, |connection, cx| {
            connection.change_setting(library_key(), Value::Array(list), cx)
        });
    }

    fn query(&self, cx: &Context<KnowledgeLibrary>) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    #[cfg(test)]
    pub fn link_your_home(&mut self, cx: &mut Context<KnowledgeLibrary>) {
        self.link(env::home_dir().into_iter().collect(), cx);
    }

    #[cfg(test)]
    pub fn search_for(
        &mut self,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<KnowledgeLibrary>,
    ) {
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
        self.search(cx);
    }

    fn search(&mut self, cx: &mut Context<KnowledgeLibrary>) {
        let query = self.query(cx);
        if query.is_empty() {
            self.searching = Task::ready(());
            self.found = None;
            return cx.notify();
        }
        self.searching = cx.spawn(async move |library, cx| {
            cx.background_executor().timer(AFTER_YOUR_LAST_KEY).await;
            let Ok((by_words, has_meaning)) = library.update(cx, |library, cx| {
                let asking = library.ask_the_library(&query, false, cx);
                (asking, library.searches_by_meaning())
            }) else {
                return;
            };
            let by_words = by_words.await;
            let is_empty = by_words.as_ref().is_ok_and(|found| found.hits.is_empty());
            let is_the_end = !has_meaning || by_words.is_err();
            if is_the_end || !is_empty {
                let shown = Found::new(&query, by_words.clone());
                library
                    .update(cx, |library, cx| library.show_found(shown, cx))
                    .ok();
            }
            if is_the_end {
                return;
            }
            let Ok(both) =
                library.update(cx, |library, cx| library.ask_the_library(&query, true, cx))
            else {
                return;
            };
            let both = both.await.or(by_words);
            library
                .update(cx, |library, cx| {
                    library.show_found(Found::new(&query, both), cx)
                })
                .ok();
        });
    }

    fn ask_the_library(
        &self,
        query: &str,
        by_meaning: bool,
        cx: &mut Context<KnowledgeLibrary>,
    ) -> Task<Result<CodeSearchResult, String>> {
        let query = query.to_string();
        let asking = self.connection.update(cx, |connection, cx| {
            connection.search_the_library(query, MOST_HITS, by_meaning, cx)
        });
        cx.background_spawn(async move { asking.await.map_err(|error| error.to_string()) })
    }

    fn show_found(&mut self, found: Found, cx: &mut Context<KnowledgeLibrary>) {
        self.found = Some(found);
        cx.notify();
    }

    fn ask_about_the_stopped(&self, cx: &mut Context<KnowledgeLibrary>) {
        let stopped = self.stopped();
        let output: Vec<String> = stopped
            .iter()
            .map(|(folder, why)| format!("{}: {why}", folder.path.display()))
            .collect();
        ask(
            labels::folders_stopped(stopped.len()),
            output.join("\n"),
            cx,
        );
    }

    fn ask_about_the_search(&self, reason: String, cx: &mut Context<KnowledgeLibrary>) {
        ask(labels::SEARCH_FAILED.to_string(), reason, cx);
    }
}

fn ask(message: String, output: String, cx: &mut Context<KnowledgeLibrary>) {
    cx.emit(AskAnAgent {
        source: ErrorSource::Index,
        shown: ShownError {
            message,
            output,
            at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
        },
        folder: None,
    });
}

fn best_of_each_file(hits: Vec<CodeHit>) -> Vec<CodeHit> {
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter(|hit| seen.insert(hit.path.clone()))
        .take(MOST_FILES)
        .collect()
}

fn library_key() -> KeyPath {
    vec![KNOWLEDGE_LIBRARY.to_string()]
}
