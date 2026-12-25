use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use futures::channel::{mpsc, oneshot};
use futures::future::join_all;
use gpui::{App, AppContext, Context, Entity, EntityId, SharedString, Subscription, Task};
use gpui_component::Rope;
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_component::input::{EditorState, InputEdit, InputEditsEvent};
use tako_protocol::CallError;
use tako_protocol::language_server::{
    Language, LanguageServer, LanguageServerEditParams, LanguageServerOpenParams, Problem,
    ServerState, Severity,
};

use super::Shown;
use super::change::Change;
use super::hover::Hooks;
use super::line_details::LineDetails;
use super::lookup::Lookups;
use super::places::{edit_of, position_of};
use super::sync::{Step, TextSync};
use crate::connection::{Connection, ConnectionEvent, ServerKey};
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::EditorView;
use crate::link_state::LinkState;

const BETWEEN_TWO_EDITS: Duration = Duration::from_millis(50);

pub struct Link {
    pub(super) sync: TextSync,
    pub(super) server: Option<ServerKey>,
    pub(super) lookups: Lookups,
    pub(super) details: LineDetails,
    owner: Option<Owner>,
    waiting: Vec<oneshot::Sender<i32>>,
    wake: mpsc::UnboundedSender<()>,
    _worker: Task<()>,
}

struct Owner {
    file: FileKey,
    text: EntityId,
    _edits: Subscription,
}

enum Sent {
    Edits(Task<()>),
    Other(Task<()>),
}

impl Link {
    fn wake(&self) {
        let _ = self.wake.unbounded_send(());
    }

    fn is_of(&self, file: &OpenFile) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|owner| owner.file == file.key && owner.text == file.text.entity_id())
    }

    pub(super) fn has_an_owner(&self) -> bool {
        self.owner.is_some()
    }

    pub(super) fn when_sent(&mut self) -> oneshot::Receiver<i32> {
        let (sent, when_sent) = oneshot::channel();
        self.waiting.push(sent);
        self.wake();
        when_sent
    }

    fn all_is_sent(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        if let Some(version) = self.sync.sent_version() {
            for sent in waiting {
                let _ = sent.send(version);
            }
        }
    }
}

fn can_link(file: &OpenFile) -> bool {
    let is_plain_file = !file.mode.is_plain && !file.is_read_only();
    is_plain_file && Language::of(&file.key.path).is_some()
}

impl EditorView {
    pub(in crate::editor) fn link_to_takod(
        connection: &Entity<Connection>,
        cx: &mut Context<EditorView>,
    ) -> [Subscription; 3] {
        [
            cx.observe_self(|view, cx| {
                view.follow_the_open_texts(cx);
                view.follow_the_caret(cx);
                view.close_the_names_you_left(cx);
                view.close_the_reason_you_left(cx);
                view.follow_the_signature(cx);
                view.leave_the_edits_you_moved_from(cx);
                view.follow_the_line_details(cx);
            }),
            cx.observe(connection, |view, _, cx| view.follow_takod(cx)),
            cx.subscribe(connection, |view, _, event, cx| match event {
                ConnectionEvent::LanguageServerProblems(found) => {
                    view.found_problems(found, cx);
                }
                ConnectionEvent::LineDetailsChanged(detail, server) => {
                    view.line_details_changed(*detail, server, cx);
                }
                _ => {}
            }),
        ]
    }

    fn follow_the_open_texts(&mut self, cx: &mut Context<EditorView>) {
        let shown = self
            .shown_file()
            .filter(|file| can_link(file))
            .map(|file| (file.key.clone(), file.text.clone()));
        if let Some((key, text)) = shown {
            self.link_the_shown_file(key, text, cx);
        }
        let files = &self.files;
        let mut closed = Vec::new();
        for (path, link) in &mut self.language.links {
            let is_open = link
                .owner
                .as_ref()
                .and_then(|owner| files.get(&owner.file))
                .is_some_and(|file| link.is_of(file));
            if !is_open && link.owner.take().is_some() {
                link.sync.close();
                link.wake();
                closed.push(path.clone());
            }
        }
        for file in closed {
            self.forget_the_problems_of(&file, cx);
        }
        self.close_what_belongs_to_another_file(cx);
    }

    fn link_the_shown_file(
        &mut self,
        file: FileKey,
        text: Entity<EditorState>,
        cx: &mut Context<EditorView>,
    ) {
        let is_linked = self
            .language
            .links
            .get(&file.path)
            .and_then(|link| link.owner.as_ref())
            .is_some_and(|owner| owner.file == file && owner.text == text.entity_id());
        if is_linked {
            return;
        }
        self.look_for_another_formatter(&file, cx).detach();
        let path = file.path.clone();
        Hooks::fill(&text, &file, cx);
        let edited = path.clone();
        let owner = Owner {
            file,
            text: text.entity_id(),
            _edits: cx.subscribe(&text, move |view, _, event: &InputEditsEvent, cx| {
                view.text_edited(&edited, event.edits(), cx);
            }),
        };
        if self.language.links.contains_key(&path) {
            self.forget_the_problems_of(&path, cx);
        }
        let link = self
            .language
            .links
            .entry(path.clone())
            .or_insert_with(|| new_link(path.clone(), cx));
        link.owner = Some(owner);
        link.lookups = Lookups::default();
        link.sync.open_again();
        link.wake();
        self.underline_what_is_known(&path, cx);
    }

    fn text_edited(
        &mut self,
        path: &Path,
        edits: &[(InputEdit, Rope)],
        cx: &mut Context<EditorView>,
    ) {
        self.language.hover = None;
        self.end_what_you_asked_in(path);
        self.leave_a_problem_in(path);
        self.unlight_the_name(cx);
        if let Some(link) = self.language.links.get_mut(path) {
            let sent = edits.iter().map(|(edit, after)| edit_of(edit, after));
            link.sync.edited(sent);
            link.wake();
        }
        let text = self.shown_file().filter(|file| file.key.path == path);
        if let Some(text) = text.map(|file| file.text.clone()) {
            let change = Change::of(edits, text.read(cx).cursor());
            self.language.reason = None;
            self.leave_the_edits_after_you_typed();
            self.complete_after_an_edit(path, change, cx);
            self.show_the_signature_after(change, cx);
        }
    }

    pub(in crate::editor) fn text_saved(&mut self, file: &FileKey) {
        let link = self.language.links.get_mut(&file.path);
        if let Some(link) =
            link.filter(|link| matches!(&link.owner, Some(owner) if &owner.file == file))
        {
            link.sync.saved();
            link.sync.try_a_refused_text_again();
            link.wake();
        }
    }

    fn follow_takod(&mut self, cx: &mut Context<EditorView>) {
        let connection = self.connection.read(cx);
        let (state, generation) = (connection.state(), connection.generation());
        let is_connected = state == LinkState::Connected;
        if is_connected && self.language.linked_at != Some(generation) {
            self.language.linked_at = Some(generation);
            self.keep_only_problems_of_open_texts();
            for link in self.language.links.values_mut() {
                link.server = None;
                link.lookups = Lookups::default();
                if link.owner.is_some() {
                    link.sync.open_again();
                }
                link.wake();
            }
        }
        for waiting in self.language.wait_for_takod.drain(..) {
            let _ = waiting.send(());
        }
        self.show_what_the_arm_does(cx);
        let shown = Shown {
            is_connected,
            server: self.shown_server(cx).cloned(),
            details: self.connection.read(cx).shown_line_details(),
        };
        if shown != self.language.shown {
            let is_running = |shown: &Shown| {
                let server = shown.server.as_ref();
                server.is_some_and(|server| server.state == ServerState::Running)
            };
            let is_ready_now = is_running(&shown) && !is_running(&self.language.shown);
            self.language.shown = shown;
            if is_ready_now {
                self.a_server_is_ready(cx);
                self.ask_for_the_line_details_again(cx);
            }
            self.fill_the_tree(cx);
            cx.notify();
        }
    }

    pub(super) fn shown_link(&self) -> Option<&Link> {
        let file = self.shown_file()?;
        let link = self.language.links.get(&file.key.path)?;
        link.is_of(file).then_some(link)
    }

    pub(in crate::editor) fn shown_server<'a>(&self, cx: &'a App) -> Option<&'a LanguageServer> {
        let key = self.shown_link()?.server.as_ref()?;
        self.connection.read(cx).language_server(key)
    }

    pub(super) fn server_of<'a>(&self, path: &Path, cx: &'a App) -> Option<&'a LanguageServer> {
        let key = self.language.links.get(path)?.server.as_ref()?;
        self.connection.read(cx).language_server(key)
    }

    pub(in crate::editor) fn a_server_answers(&self, cx: &App) -> bool {
        self.shown_server(cx).is_some_and(|server| {
            matches!(
                server.state,
                ServerState::Starting | ServerState::Running | ServerState::Stopped
            )
        })
    }

    pub(in crate::editor) fn a_server_can_answer(&self, cx: &App) -> bool {
        self.shown_server(cx).is_some_and(|server| {
            matches!(server.state, ServerState::Running | ServerState::Stopped)
        })
    }

    fn send_next(&mut self, path: &Path, cx: &mut Context<EditorView>) -> Option<Sent> {
        let link = self.language.links.get_mut(path)?;
        let Some(step) = link.sync.next_step() else {
            link.all_is_sent();
            if link.owner.is_none() {
                self.language.links.remove(path);
            }
            return None;
        };
        let connection = self.connection.clone();
        let path = path.to_path_buf();
        Some(match step {
            Step::Open { version } => Sent::Other(self.open_the_text(path, version, cx)?),
            Step::Edit { version, edits } => {
                let params = LanguageServerEditParams {
                    path: path.clone(),
                    version,
                    edits,
                };
                let sending =
                    connection.update(cx, |connection, cx| connection.edit_text(params, cx));
                let generation = self.language.linked_at;
                Sent::Edits(cx.spawn(async move |view, cx| {
                    let failed = sending.await.is_err();
                    view.update(cx, |view, _| {
                        if failed && view.language.linked_at == generation {
                            view.open_the_text_again(&path);
                        }
                    })
                    .ok();
                }))
            }
            Step::Save => {
                let saving =
                    connection.update(cx, |connection, cx| connection.text_saved(path, cx));
                Sent::Other(cx.background_spawn(async move {
                    saving.await.ok();
                }))
            }
            Step::Close => {
                let closing =
                    connection.update(cx, |connection, cx| connection.close_text(path, cx));
                Sent::Other(cx.background_spawn(async move {
                    closing.await.ok();
                }))
            }
        })
    }

    fn open_the_text(
        &mut self,
        path: PathBuf,
        version: i32,
        cx: &mut Context<EditorView>,
    ) -> Option<Task<()>> {
        let owner = self.language.links.get(&path)?.owner.as_ref()?;
        let file = self.files.get(&owner.file)?;
        let params = LanguageServerOpenParams {
            session: owner.file.session.clone(),
            path: path.clone(),
            version,
            text: file.now(cx).to_string(),
        };
        let generation = self.language.linked_at;
        let opening = self
            .connection
            .update(cx, |connection, cx| connection.open_text(params, cx));
        Some(cx.spawn(async move |view, cx| {
            let opened = opening.await;
            view.update(cx, |view, cx| {
                if view.language.linked_at == generation {
                    view.text_opened(&path, opened, cx);
                }
            })
            .ok();
        }))
    }

    fn text_opened(
        &mut self,
        path: &Path,
        opened: Result<ServerKey, CallError>,
        cx: &mut Context<EditorView>,
    ) {
        let Some(link) = self.language.links.get_mut(path) else {
            return;
        };
        match opened {
            Ok(server) => link.server = Some(server),
            Err(error) => {
                tracing::debug!(%error, "takod can't open a text for a language server");
                link.sync.refused();
            }
        }
        self.follow_takod(cx);
    }

    fn open_the_text_again(&mut self, path: &Path) {
        if let Some(link) = self.language.links.get_mut(path) {
            link.sync.open_again();
            link.wake();
        }
    }

    pub(super) fn sent_version_of(&self, file: &Path) -> Option<i32> {
        let link = self.language.links.get(file)?;
        link.has_an_owner().then(|| link.sync.sent_version())?
    }

    pub(super) fn version_in_takod(&self, file: &OpenFile) -> Option<i32> {
        let link = self.language.links.get(&file.key.path)?;
        link.is_of(file).then(|| link.sync.sent_version())?
    }

    pub(super) fn when_every_text_is_sent(&mut self) -> impl Future<Output = ()> + use<> {
        let links = self.language.links.values_mut();
        let sending: Vec<_> = links.map(Link::when_sent).collect();
        async move {
            join_all(sending).await;
        }
    }

    pub(super) fn underline(
        &self,
        file: &Path,
        problems: &[Problem],
        cx: &mut Context<EditorView>,
    ) {
        let link = self.language.links.get(file);
        let owner = link.and_then(|link| link.owner.as_ref());
        let Some(file) = owner.and_then(|owner| self.files.get(&owner.file)) else {
            return;
        };
        file.text.clone().update(cx, |state, cx| {
            let text = state.text().clone();
            if let Some(shown) = state.diagnostics_mut() {
                shown.reset(&text);
                shown.extend(problems.iter().map(|problem| diagnostic(problem, &text)));
            }
            cx.notify();
        });
    }
}

fn new_link(path: PathBuf, cx: &mut Context<EditorView>) -> Link {
    let (wake, mut woken) = mpsc::unbounded();
    let worker = cx.spawn(async move |view, cx| {
        while woken.next().await.is_some() {
            while let Ok(Some(sent)) = view.update(cx, |view, cx| view.send_next(&path, cx)) {
                match sent {
                    Sent::Edits(sending) => {
                        let gap = cx.background_executor().timer(BETWEEN_TWO_EDITS);
                        sending.await;
                        gap.await;
                    }
                    Sent::Other(sending) => sending.await,
                }
            }
        }
    });
    Link {
        sync: TextSync::new(),
        server: None,
        lookups: Lookups::default(),
        details: LineDetails::default(),
        owner: None,
        waiting: Vec::new(),
        wake,
        _worker: worker,
    }
}

fn diagnostic(problem: &Problem, text: &Rope) -> Diagnostic {
    let severity = match problem.severity {
        Severity::Error => DiagnosticSeverity::Error,
        Severity::Warning => DiagnosticSeverity::Warning,
        Severity::Info => DiagnosticSeverity::Info,
        Severity::Hint => DiagnosticSeverity::Hint,
    };
    let range: Range<_> = position_of(text, problem.start)..position_of(text, problem.end);
    Diagnostic::new(range, as_plain_markdown(&problem.message)).with_severity(severity)
}

fn as_plain_markdown(message: &str) -> SharedString {
    let mut plain = String::with_capacity(message.len());
    for letter in message.chars() {
        match letter {
            '\n' => plain.push_str("\\\n"),
            _ if letter.is_ascii_punctuation() => plain.extend(['\\', letter]),
            _ => plain.push(letter),
        }
    }
    plain.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_shows_as_it_is_and_never_as_markdown() {
        assert_eq!(
            as_plain_markdown("Type '![x](https://example.com)'\nis wrong"),
            "Type \\'\\!\\[x\\]\\(https\\:\\/\\/example\\.com\\)\\'\\\nis wrong"
        );
    }
}
