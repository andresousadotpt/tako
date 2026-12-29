use std::path::Path;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, ClipboardItem, Context, Div, EventEmitter,
    FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, SharedString,
    Styled, Task, Window, div, px,
};
use tako_protocol::language_server::{
    LanguageServer, LanguageServerChoices, LanguageServerChoicesParams, LanguageServerChooseParams,
    ServerState,
};
use tako_protocol::trust::TrustPlace;
use tako_protocol::{CallError, code};

use super::choice::{Answers, Choice};
use super::choice_card::choice_card;
use super::kept_answers::{AskedIn, Question};
use super::labels::{self, Here};
use super::review_card::review_card;
use super::scratch_card::scratch_card;
use super::status::{Act, ServerNote, server_note};
use crate::connection::ServerKey;
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::{EditorView, Failure};
use crate::editor::who::who_wrote;
use crate::parts::repo_badge::{is_scratch, name_of_folder, name_of_repo};
use crate::parts::status_line::{OnClick, StatusNote, status_button};
use crate::theme::{TakoTheme, hsla};
use tako_protocol::repo_or_folder::RepoOrFolder;

const STATUS_LINE: f32 = 24.;
const FROM_THE_LEFT: f32 = 84.;
const NARROW_MARGIN: f32 = 24.;
const FROM_THE_TOP: f32 = 44.;
const GIVES_WAY_FIRST: f32 = 100_000.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRepoTrust(pub TrustPlace);

pub struct Card {
    pub(super) file: FileKey,
    pub(super) repo: SharedString,
    pub(super) choice: Choice,
    question: Option<Question>,
    pub(super) keeps_answers: bool,
    kind: Kind,
    focus: FocusHandle,
    is_sending: bool,
    save_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Choice,
    Review,
}

pub(super) struct Placed {
    pub card: Div,
    pub width: f32,
    pub from_the_bottom: f32,
}

impl EventEmitter<ReviewRepoTrust> for EditorView {}

impl Kind {
    fn for_choice(self, choice: &Choice) -> Kind {
        match self {
            Kind::Review if choice.only_change().is_some() => Kind::Review,
            Kind::Review | Kind::Choice => Kind::Choice,
        }
    }
}

impl Card {
    pub(super) fn title(&self) -> String {
        labels::when_may_it_run(self.choice.choices.language, &self.repo)
    }

    pub(super) fn has_failed_save(&self) -> bool {
        self.save_error.is_some()
    }

    pub(super) fn why_not_saved(&self) -> Option<String> {
        let why = self.save_error.as_ref()?;
        Some(match self.kind {
            Kind::Choice => labels::couldnt_save_your_choice(why),
            Kind::Review => labels::couldnt_save_your_answer(why),
        })
    }
}

fn here(file: &OpenFile, cx: &App) -> Here {
    match &file.disk.place {
        Some(place) if is_scratch(&place.folder.badge, cx) => Here::ScratchFolder,
        Some(place) if place.folder.is_worktree => Here::ArmsWorktree,
        _ => Here::YourFolder,
    }
}

pub(super) fn repo_or_folder(file: &OpenFile) -> RepoOrFolder {
    match &file.disk.place {
        Some(place) => RepoOrFolder::of(place.folder.repo.as_ref()),
        None => RepoOrFolder::Repo,
    }
}

impl EditorView {
    pub(in crate::editor) fn shown_repo_or_folder(&self) -> RepoOrFolder {
        self.shown_file().map_or(RepoOrFolder::Repo, repo_or_folder)
    }

    pub(in crate::editor) fn language_server_kind(&self, cx: &App) -> Option<&'static str> {
        let is_ready = self.shown_server(cx)?.state == ServerState::Running;
        is_ready.then_some(labels::READY)
    }

    fn what_to_say(&self, file: &OpenFile, cx: &App) -> Option<ServerNote> {
        if let Some(says) = self.edit_note(file) {
            return Some(says.clone());
        }
        let found_none = self.language.found_none.as_ref();
        if let Some(asked) = found_none.filter(|asked| asked.file == file.key) {
            return Some(ServerNote::plain(labels::found_none(asked.kind)));
        }
        self.shown_link()?;
        if !self.language.shown.is_connected {
            return Some(ServerNote::plain(labels::WAITING_FOR_TAKOD));
        }
        if let Some(which) = self.which_problem() {
            return Some(which);
        }
        Some(self.note_about(self.shown_server(cx)?, file, cx))
    }

    pub(super) fn note_about(
        &self,
        server: &LanguageServer,
        file: &OpenFile,
        cx: &App,
    ) -> ServerNote {
        let changed_by = server
            .file
            .as_deref()
            .and_then(|changed| self.who_wrote(file, changed, cx));
        server_note(
            server,
            changed_by.as_deref(),
            self.problem_count(),
            repo_or_folder(file),
        )
    }

    pub(in crate::editor) fn language_note(
        &self,
        file: &OpenFile,
        cx: &Context<EditorView>,
    ) -> Option<StatusNote> {
        let note = self.what_to_say(file, cx)?;
        let button = note.act.map(|act| {
            let label = act.label();
            let click = cx.listener(move |view, _, window, cx| view.act(act.clone(), window, cx));
            status_button("language-server-button", label, click, cx)
        });
        Some(StatusNote {
            text: note.text.into(),
            tone: note.tone,
            command: note.command.map(SharedString::from),
            button,
            on_click: note.opens_the_problems.then(|| {
                let open = cx.listener(|view, _: &ClickEvent, window, cx| {
                    view.open_the_problems(window, cx);
                });
                Box::new(open) as OnClick
            }),
        })
    }

    #[cfg(test)]
    pub fn status_text(&self, cx: &App) -> Option<String> {
        let note = self.what_to_say(self.shown_file()?, cx)?;
        Some(note.text)
    }

    #[cfg(test)]
    pub fn card_title(&self) -> Option<String> {
        self.language.card.as_ref().map(Card::title)
    }

    #[cfg(test)]
    pub fn press_status_button(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let act = self
            .shown_file()
            .and_then(|file| self.what_to_say(file, cx))
            .and_then(|note| note.act)
            .expect("the status line has no button");
        self.act(act, window, cx);
    }

    pub(super) fn who_wrote(
        &self,
        file: &OpenFile,
        program_file: &Path,
        cx: &App,
    ) -> Option<String> {
        let place = file.disk.place.as_ref();
        let folder = &place.filter(|place| place.folder.is_worktree)?.folder;
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(&file.key.session)?;
        let arm = who_wrote(program_file, &folder.path, live)?;
        Some(arm.to_string())
    }

    pub(super) fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<EditorView>) {
        match act {
            Act::Choose | Act::Change => self.open_card(Kind::Choice, window, cx),
            Act::ReviewTheFile => self.open_card(Kind::Review, window, cx),
            Act::TrustTheRepo => self.review_the_repos_trust(cx),
            Act::Copy(command) => cx.write_to_clipboard(ClipboardItem::new_string(command)),
            Act::TryAgain => self.start_the_shown_server(cx),
            Act::OpenATerminal => self.open_a_terminal_here(cx),
            Act::UndoRename => self.undo_the_rename(window, cx),
            Act::UndoRefactoring => self.undo_the_refactoring(window, cx),
        }
    }

    fn review_the_repos_trust(&mut self, cx: &mut Context<EditorView>) {
        let folder = self
            .shown_file()
            .and_then(|file| file.disk.place.as_ref())
            .map(|place| place.folder.ask_from.clone());
        if let Some(folder) = folder {
            cx.emit(ReviewRepoTrust(TrustPlace::Folder(folder)));
        }
    }

    fn start_the_shown_server(&mut self, cx: &mut Context<EditorView>) {
        let server = self.shown_link().and_then(|link| link.server.clone());
        if let Some(server) = server {
            self.start_the_server(server, cx).detach();
        }
    }

    pub(super) fn start_the_server(
        &self,
        server: ServerKey,
        cx: &mut Context<EditorView>,
    ) -> Task<()> {
        let starting = self.connection.update(cx, |connection, cx| {
            connection.start_language_server(server, cx)
        });
        cx.background_spawn(async move {
            if let Err(error) = starting.await {
                tracing::warn!(%error, "can't start the language server again");
            }
        })
    }

    fn open_card(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file().map(|file| file.key.clone()) else {
            return;
        };
        let loading = self.load_choices(&file, cx);
        cx.spawn_in(window, async move |view, cx| {
            let choices = loading.await;
            view.update_in(cx, |view, window, cx| match choices {
                Ok(choices) => view.show_card(kind, &file, choices, window, cx),
                Err(error) => tracing::warn!(%error, "can't read the language server's choices"),
            })
            .ok();
        })
        .detach();
    }

    fn load_choices(
        &self,
        file: &FileKey,
        cx: &mut Context<EditorView>,
    ) -> gpui::Task<Result<LanguageServerChoices, CallError>> {
        let params = LanguageServerChoicesParams {
            session: file.session.clone(),
            path: file.path.clone(),
        };
        self.connection.update(cx, |connection, cx| {
            connection.language_server_choices(params, cx)
        })
    }

    fn show_card(
        &mut self,
        kind: Kind,
        key: &FileKey,
        choices: LanguageServerChoices,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.shown_file().filter(|file| &file.key == key) else {
            return;
        };
        let mut choice = Choice::new(choices, here(file, cx));
        let kind = kind.for_choice(&choice);
        let folder = file.disk.place.as_ref().map(|place| &place.folder);
        let repo = folder.map_or_else(String::new, |folder| match &folder.repo {
            Some(repo) => name_of_repo(repo, cx),
            None => name_of_folder(&folder.path, cx),
        });
        let question = folder.map(|folder| Question {
            place: match &folder.repo {
                Some(repo) => AskedIn::Repo(repo.clone()),
                None => AskedIn::Folder(folder.path.clone()),
            },
            language: choice.choices.language,
        });
        self.put_the_card_away();
        let kept = question
            .as_ref()
            .filter(|_| kind == Kind::Choice)
            .and_then(|question| self.language.kept_answers.take(question));
        if let Some(answers) = kept {
            choice.pick(answers);
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.language.card = Some(Card {
            file: key.clone(),
            repo: repo.into(),
            question,
            keeps_answers: kept.is_some(),
            kind,
            choice,
            focus,
            is_sending: false,
            save_error: None,
        });
        self.close_hover_card(cx);
        cx.notify();
    }

    pub(super) fn change_the_choice(
        &mut self,
        change: impl FnOnce(&mut Choice),
        cx: &mut Context<EditorView>,
    ) {
        if let Some(card) = self.language.card.as_mut().filter(|card| !card.is_sending) {
            change(&mut card.choice);
            cx.notify();
        }
    }

    pub fn send_the_choice(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if let Some(card) = &self.language.card {
            self.send_answers(card.choice.answers(), window, cx);
        }
    }

    pub(super) fn send_answers(
        &mut self,
        answers: Answers,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(card) = self.language.card.as_mut().filter(|card| !card.is_sending) else {
            return;
        };
        card.is_sending = true;
        card.save_error = None;
        let file = card.file.clone();
        let question = card.question.clone();
        let params = LanguageServerChooseParams {
            session: file.session.clone(),
            path: file.path.clone(),
            run_in: answers.run_in,
            repo_code: answers.repo_code,
            digest: card.choice.choices.digest.clone(),
        };
        let choosing = self.connection.update(cx, |connection, cx| {
            connection.choose_language_server(params, cx)
        });
        cx.spawn_in(window, async move |view, cx| {
            let chosen = choosing.await;
            view.update_in(cx, |view, window, cx| {
                if let (Ok(_), Some(question)) = (&chosen, &question) {
                    view.language.kept_answers.forget(question);
                }
                view.choice_answered(&file, chosen, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn choice_answered(
        &mut self,
        file: &FileKey,
        chosen: Result<ServerKey, CallError>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(card) = self
            .language
            .card
            .as_mut()
            .filter(|card| &card.file == file)
        else {
            return;
        };
        match chosen {
            Ok(_) => self.close_card(window, cx),
            Err(CallError::Rpc(error)) if error.code == code::TRUST_CHANGED => {
                self.load_the_card_again(window, cx);
            }
            Err(error) => {
                tracing::warn!(%error, "can't save the choice of a language server");
                card.is_sending = false;
                card.save_error = Some(error.to_string());
                cx.notify();
            }
        }
    }

    fn load_the_card_again(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(file) = self.language.card.as_ref().map(|card| card.file.clone()) else {
            return;
        };
        let loading = self.load_choices(&file, cx);
        cx.spawn_in(window, async move |view, cx| {
            let choices = loading.await;
            view.update(cx, |view, cx| {
                let card = view.language.card.as_mut();
                let Some(card) = card.filter(|card| card.file == file) else {
                    return;
                };
                card.is_sending = false;
                match choices {
                    Ok(choices) => {
                        card.choice = card.choice.with_new_choices(choices);
                        card.kind = card.kind.for_choice(&card.choice);
                    }
                    Err(error) => card.save_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn ask_an_agent_about_the_failed_save(&mut self, cx: &mut Context<EditorView>) {
        let Some(card) = self.language.card.as_ref() else {
            return;
        };
        let Some(why) = card.why_not_saved() else {
            return;
        };
        let file = self.files.get(&card.file);
        let failure = Failure {
            path: &card.file.path,
            place: file.and_then(|file| file.disk.place.as_ref()),
            message: why.into(),
        };
        self.ask_an_agent_about(&failure, cx);
        if let Some(card) = self.language.card.as_mut() {
            card.keeps_answers = card.kind == Kind::Choice;
        }
    }

    pub(super) fn close_card(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if let Some(card) = self.language.card.take() {
            if let (Kind::Choice, Some(question)) = (card.kind, &card.question) {
                self.language.kept_answers.forget(question);
            }
            self.focus_the_text(window, cx);
            cx.notify();
        }
    }

    fn put_the_card_away(&mut self) {
        let Some(card) = self.language.card.take().filter(|card| card.keeps_answers) else {
            return;
        };
        if let Some(question) = card.question {
            let answers = card.choice.answers();
            self.language.kept_answers.keep(question, answers);
        }
    }

    pub(super) fn close_what_belongs_to_another_file(&mut self, cx: &App) {
        self.leave_a_problem_you_moved_from(cx);
        let shown = self.shown_file().map(|file| &file.key);
        let is_shown = |file: &FileKey| shown == Some(file);
        let keeps_the_card = self
            .language
            .card
            .as_ref()
            .is_none_or(|card| is_shown(&card.file));
        let keeps_the_hover = self
            .language
            .hover
            .as_ref()
            .is_none_or(|card| self.hover_card_still_fits(card, cx));
        let keeps_the_tree = self
            .symbol_tree
            .as_ref()
            .is_none_or(|tree| is_shown(&tree.file));
        if !keeps_the_tree {
            self.symbol_tree = None;
        }
        if !keeps_the_card {
            self.put_the_card_away();
        }
        if !keeps_the_hover {
            self.language.hover = None;
        }
    }

    pub(in crate::editor) fn key_pressed(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if event.keystroke.key != "escape" || self.menu.is_some() {
            return;
        }
        if self.language.reason.take().is_some() || self.language.signature.take().is_some() {
            cx.stop_propagation();
            cx.notify();
        } else if self.language.hover.is_some() || self.language.card.is_some() {
            cx.stop_propagation();
            self.close_hover_card(cx);
            self.close_card(window, cx);
        } else if self.shows_a_problem_card() {
            cx.stop_propagation();
            self.close_the_problem_card(cx);
        } else if self.shown_list().is_some() {
            cx.stop_propagation();
            self.close_list(window, cx);
        } else if self.shown_calls().is_some() {
            cx.stop_propagation();
            self.close_the_calls(window, cx);
        } else if self.shows_the_problem_list() {
            cx.stop_propagation();
            self.close_the_problems(window, cx);
        }
    }

    pub(in crate::editor) fn render_card(&self, cx: &Context<EditorView>) -> Option<AnyElement> {
        let card = self.language.card.as_ref()?;
        let file = self.shown_file().filter(|file| file.key == card.file)?;
        let ask_error = self
            .ask_error_about(&card.file.path)
            .filter(|_| card.has_failed_save());
        let placed = match (card.kind, card.choice.only_change()) {
            (Kind::Review, Some(changed)) => {
                let by = self.who_wrote(file, &changed.path, cx);
                review_card(card, changed, by.as_deref(), ask_error, cx)
            }
            (Kind::Review | Kind::Choice, _) => {
                let mut arms = card
                    .choice
                    .changed_files()
                    .into_iter()
                    .map(|changed| self.who_wrote(file, &changed.path, cx));
                let first = arms.next().flatten();
                let by = first.filter(|first| arms.all(|arm| arm.as_ref() == Some(first)));
                match card.choice.here {
                    Here::ScratchFolder => scratch_card(card, by.as_deref(), ask_error, cx),
                    Here::YourFolder | Here::ArmsWorktree => {
                        choice_card(card, by.as_deref(), ask_error, cx)
                    }
                }
            }
        };
        let margin = || div().w(px(NARROW_MARGIN)).flex_none();
        let indent = div().w(px(FROM_THE_LEFT - NARROW_MARGIN)).min_w_0();
        let indent = {
            let mut indent = indent;
            indent.style().flex_shrink = Some(GIVES_WAY_FIRST);
            indent
        };
        let shown = placed
            .card
            .track_focus(&card.focus)
            .occlude()
            .flex()
            .flex_col()
            .min_w_0()
            .max_h_full()
            .w(px(placed.width))
            .rounded(px(12.))
            .text_color(hsla(cx.palette().text_soft));
        Some(
            div()
                .absolute()
                .top(px(FROM_THE_TOP))
                .bottom(px(STATUS_LINE + placed.from_the_bottom))
                .left_0()
                .right_0()
                .flex()
                .items_end()
                .child(margin())
                .child(indent)
                .child(shown)
                .child(margin())
                .into_any_element(),
        )
    }
}
