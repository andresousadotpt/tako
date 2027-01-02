use std::fs;
use std::time::Duration;

use crate::agent_catalog::{AgentCatalogDialog, OpenTheCatalog};
use crate::focus;
use futures::future::{Either, select};
use gpui::prelude::FluentBuilder;

use gpui::{
    Action, App, AppContext, ClipboardItem, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, Styled, Subscription, Task, Window, div,
};
use gpui_base::{TextSelection, TextSelectionLayer};
use gpui_component::ActiveTheme;
use gpui_component::input::{Copy, InputEvent, InputState};
use gpui_kit_assets::IconName;
use tako_app::live_sessions::LiveSession;
use tako_app::terminal::TerminalKey;
use tako_platform::launch_agent;
use tako_protocol::ask::{ErrorAskParams, ErrorAskResult, ErrorSource};
use tako_protocol::bot::BotRun;
use tako_protocol::note::NoteId;
use tako_protocol::notifier::{About, AppShowParams};
use tako_protocol::practice::PracticeItem;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::TrustPlace;
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};

use crate::actions::{
    AddFolder, CloseWindow, DeleteShownSession, NewNote, NewSession, OpenInTerminal, SetMode,
    StopSessionArms,
};
use crate::arms_page::ArmsPage;
use crate::arms_page::not_trusted::ReviewTheRepo;
use crate::bots_page::{BotsPage, OpenABotsFile, OpenSettingsAt};
use crate::brain_map::{BrainMap, BrainMapEvent};
use crate::clear_card::BackToProgress;
use crate::clear_card::place::{self, CodePlace};
use crate::connection::Connection;
use crate::connection::folder_saves::Saved;
use crate::crash_question::CrashQuestion;
use crate::delete_session::{DeleteEvent, DeleteSession};
use crate::editor::language_server::card::ReviewRepoTrust;
use crate::editor::menu::NewTerminalHere;
use crate::editor::open_files::{FileKey, UnsavedFile};
use crate::editor::palette_actions::is_for_the_editor;
use crate::editor::question::{Answer, Answered, Leaving, SaveQuestion, Unsaved};
use crate::editor::view::OpenInEditor;
use crate::link_state::{BannerAction, LinkState};
use crate::main_area::Views;
use crate::new_session::{NewSessionView, StartTask};
use crate::notes_page::NotesPage;
use crate::open_in_terminal::{ReviewTrust, ShowTerminal};
use crate::pages::Page;
use crate::palette::overlay;
use crate::palette::registry::{PaletteAction, When};
use crate::palette::rows::PickedFile;
use crate::palette::view::{OnScreen, OnlyGroup, PaletteEvent, PaletteView, Place};
use crate::practice_page::PracticePage;
use crate::progress_page::{ProgressPage, Start, ToClear};
use crate::rename_session::RenameSession;
use crate::repos_page::{ReposPage, StartASession};
use crate::restart_question::RestartQuestion;
use crate::schedules_page::SchedulesPage;
use crate::session_menu::{DeletePicked, RenamePicked, SessionMenu};
use crate::session_status;
use crate::session_view::saved_answers::OpenTheNote;
use crate::session_view::{AskAnAgent, SessionView, StartWith};
use crate::settings_page::{SettingsPage, agents::SignIn, sections::Section};
use crate::side_pane::SaveAsAFolder;
use crate::sidebar::{self, SidebarData};
use crate::{appearance, labels, main_area, shell};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Home,
    Page(Page),
    Settings,
    Session(SessionId),
}

pub const PALETTE_ACTIONS: &[PaletteAction] = &[
    PaletteAction {
        name: labels::NEW_SESSION,
        keywords: &["start", "task"],
        icon: IconName::Plus,
        when: When::Always,
        action: || Box::new(NewSession),
    },
    PaletteAction {
        name: labels::notes::NEW_NOTE,
        keywords: &["write", "keep", "markdown"],
        icon: IconName::FileText,
        when: When::Always,
        action: || Box::new(NewNote),
    },
];

struct OpenPalette {
    view: Entity<PaletteView>,
    had_focus: Option<FocusHandle>,
    _events: Subscription,
}

const LONGEST_WAIT_FOR_YOUR_NOTES: Duration = Duration::from_secs(3);

pub struct Workspace {
    connection: Entity<Connection>,
    selection: Selection,
    session_view: Entity<SessionView>,
    new_session_view: Entity<NewSessionView>,
    settings_page: Entity<SettingsPage>,
    agent_catalog: Entity<AgentCatalogDialog>,
    arms_page: Entity<ArmsPage>,
    bots_page: Entity<BotsPage>,
    brain_map: Entity<BrainMap>,
    notes_page: Entity<NotesPage>,
    practice_page: Entity<PracticePage>,
    repos_page: Entity<ReposPage>,
    schedules_page: Entity<SchedulesPage>,
    progress_page: Entity<ProgressPage>,
    session_menu: Entity<SessionMenu>,
    rename_session: Entity<RenameSession>,
    delete_session: Entity<DeleteSession>,
    restart_question: Entity<RestartQuestion>,
    crash_question: Entity<CrashQuestion>,
    save_question: Entity<SaveQuestion>,
    search: Entity<InputState>,
    focus_handle: FocusHandle,
    asking: bool,
    finding_code: Task<()>,
    saving_your_notes: Task<()>,
    left_for_a_delete: Option<SessionId>,
    reads_a_file_of: Option<Box<BotRun>>,
    palette: Option<OpenPalette>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Workspace {
        let focus_handle = cx.focus_handle();
        let session_view = cx.new(|cx| SessionView::new(connection.clone(), window, cx));
        let editor = session_view.read(cx).editor().clone();
        let terminal_box = session_view.read(cx).terminal_box().clone();
        let new_session_view = cx.new(|cx| NewSessionView::new(connection.clone(), window, cx));
        new_session_view.update(cx, |view, cx| view.show(None, cx));
        let settings_page = cx.new(|cx| SettingsPage::new(connection.clone(), window, cx));
        let agent_catalog = cx.new(|cx| AgentCatalogDialog::new(connection.clone(), window, cx));
        let arms_page = cx.new(|cx| ArmsPage::new(connection.clone(), window, cx));
        let bots_page = cx.new(|cx| BotsPage::new(connection.clone(), window, cx));
        let brain_map = cx.new(|cx| BrainMap::new(connection.clone(), window, cx));
        let notes_page = cx.new(|cx| NotesPage::new(connection.clone(), window, cx));
        let practice_page = cx.new(|cx| PracticePage::new(connection.clone(), window, cx));
        let repos_page = cx.new(|cx| ReposPage::new(connection.clone(), window, cx));
        let schedules_page = cx.new(|cx| SchedulesPage::new(connection.clone(), cx));
        let progress_page = cx.new(|cx| ProgressPage::new(connection.clone(), cx));
        let session_menu = cx.new(|cx| SessionMenu::new(connection.clone(), cx));
        let rename_session = cx.new(|cx| RenameSession::new(connection.clone(), cx));
        let delete_session = cx.new(|cx| DeleteSession::new(connection.clone(), window, cx));
        let save_question = cx.new(|_| SaveQuestion::default());
        let restart_question = cx
            .new(|cx| RestartQuestion::new(connection.clone(), save_question.clone(), window, cx));
        let crash_question = cx.new(|cx| {
            CrashQuestion::new(
                connection.clone(),
                save_question.clone(),
                restart_question.clone(),
                window,
                cx,
            )
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH_SESSIONS));
        focus_handle.focus(window, cx);
        let clear_card = session_view.read(cx).clear_card().clone();
        let debt_reminder = session_view.read(cx).debt_reminder().clone();
        let subscriptions = vec![
            cx.observe(&connection, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |workspace, window, cx| {
                workspace.says_if_in_front(window.is_window_active(), cx)
            }),
            cx.on_release(|workspace, cx| workspace.says_if_in_front(false, cx)),
            cx.observe(&practice_page, |_, _, cx| cx.notify()),
            cx.observe(&delete_session, |_, _, cx| cx.notify()),
            cx.observe(&agent_catalog, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &settings_page,
                window,
                |workspace, _, _: &OpenTheCatalog, window, cx| {
                    workspace.open_the_agent_catalog(window, cx)
                },
            ),
            cx.subscribe_in(
                &settings_page,
                window,
                |workspace, _, to: &SignIn, window, cx| workspace.sign_in(to, window, cx),
            ),
            cx.subscribe_in(
                &new_session_view,
                window,
                |workspace, _, _: &OpenTheCatalog, window, cx| {
                    workspace.open_the_agent_catalog(window, cx)
                },
            ),
            cx.observe(&rename_session, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &session_menu,
                window,
                |workspace, _, picked: &RenamePicked, window, cx| {
                    workspace
                        .rename_session
                        .update(cx, |rename, cx| rename.open(&picked.0, window, cx))
                },
            ),
            cx.subscribe_in(
                &session_view,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &settings_page,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &schedules_page,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe(
                &schedules_page,
                |workspace, _, review: &ReviewTheRepo, cx| workspace.review_the_repo(review, cx),
            ),
            cx.observe(&schedules_page, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &bots_page,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe(&bots_page, |workspace, _, review: &ReviewTheRepo, cx| {
                workspace.review_the_repo(review, cx)
            }),
            cx.subscribe_in(
                &bots_page,
                window,
                |workspace, _, at: &OpenSettingsAt, window, cx| {
                    workspace.open_settings(Some(at.0), window, cx)
                },
            ),
            cx.subscribe_in(
                &bots_page,
                window,
                |workspace, _, opened: &OpenABotsFile, window, cx| {
                    workspace.read_a_bots_file(opened, window, cx)
                },
            ),
            cx.observe(&bots_page, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &repos_page,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &brain_map,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &brain_map,
                window,
                |workspace, _, event: &BrainMapEvent, window, cx| {
                    workspace.leave_the_brain_map(event.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &notes_page,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &progress_page,
                window,
                |workspace, _, start: &Start, window, cx| {
                    workspace.open_the_code_of(start.0.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &debt_reminder,
                window,
                |workspace, _, start: &Start, window, cx| {
                    workspace.open_the_code_of(start.0.clone(), window, cx)
                },
            ),
            cx.subscribe(&clear_card, |workspace, _, _: &BackToProgress, cx| {
                workspace.select(Selection::Page(Page::Progress), cx)
            }),
            cx.subscribe(&repos_page, |workspace, _, _: &StartASession, cx| {
                workspace.select(Selection::Home, cx)
            }),
            cx.subscribe(&arms_page, |workspace, _, review: &ReviewTheRepo, cx| {
                workspace.review_the_repo(review, cx)
            }),
            cx.subscribe_in(
                &arms_page,
                window,
                |workspace, _, ask: &AskAnAgent, window, cx| {
                    workspace.ask_an_agent(ask.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &session_view,
                window,
                |workspace, _, open: &OpenTheNote, window, cx| {
                    workspace.open_note(open.0.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &session_view,
                window,
                |workspace, _, start: &StartWith, window, cx| {
                    let (folders, prompt) = (start.folders.clone(), start.prompt.clone());
                    workspace.go_to(Selection::Home, window, cx);
                    workspace.new_session_view.update(cx, |view, cx| {
                        view.start_with(folders, prompt, window, cx);
                    });
                },
            ),
            cx.subscribe_in(
                &session_view,
                window,
                |workspace, _, save: &SaveAsAFolder, window, cx| {
                    workspace.leave(Leaving::ScratchFolder(save.0.clone()), window, cx)
                },
            ),
            cx.subscribe_in(
                &editor,
                window,
                |workspace, _, here: &NewTerminalHere, window, cx| {
                    workspace.leave(Leaving::EditorForATerminal(here.clone()), window, cx)
                },
            ),
            cx.subscribe_in(
                &terminal_box,
                window,
                |workspace, _, shown: &ShowTerminal, window, cx| {
                    workspace.leave(Leaving::EditorForAnArm(shown.0.clone()), window, cx)
                },
            ),
            cx.subscribe(&terminal_box, |workspace, _, review: &ReviewTrust, cx| {
                workspace
                    .session_view
                    .update(cx, |view, cx| view.review_trust(review.0.clone(), cx))
            }),
            cx.subscribe_in(
                &new_session_view,
                window,
                |workspace, _, task: &StartTask, window, cx| {
                    workspace.start_task(task.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &session_menu,
                window,
                |workspace, _, picked: &DeletePicked, window, cx| {
                    workspace.delete_session(picked.0.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &delete_session,
                window,
                |workspace, _, event, window, cx| workspace.on_delete_event(event, window, cx),
            ),
            cx.subscribe_in(
                &save_question,
                window,
                |workspace, _, answered: &Answered, window, cx| {
                    workspace.save_question_answered(answered, window, cx)
                },
            ),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.observe_window_appearance(window, |_, _, cx| appearance::follow_macos(cx)),
        ];
        ask_before_the_window_closes(window, cx);
        Workspace {
            connection,
            selection: Selection::Home,
            session_view,
            new_session_view,
            settings_page,
            agent_catalog,
            arms_page,
            brain_map,
            notes_page,
            practice_page,
            repos_page,
            schedules_page,
            bots_page,
            progress_page,
            session_menu,
            rename_session,
            delete_session,
            restart_question,
            crash_question,
            save_question,
            search,
            focus_handle,
            asking: false,
            finding_code: Task::ready(()),
            saving_your_notes: Task::ready(()),
            left_for_a_delete: None,
            reads_a_file_of: None,
            palette: None,
            _subscriptions: subscriptions,
        }
    }

    #[cfg(test)]
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    #[cfg(test)]
    pub fn deleting(&self) -> &Entity<DeleteSession> {
        &self.delete_session
    }

    #[cfg(test)]
    pub fn renaming(&self) -> &Entity<RenameSession> {
        &self.rename_session
    }

    #[cfg(test)]
    pub fn save_question(&self) -> &Entity<SaveQuestion> {
        &self.save_question
    }

    #[cfg(test)]
    pub fn session_view(&self) -> &Entity<SessionView> {
        &self.session_view
    }

    #[cfg(test)]
    pub fn settings_page(&self) -> &Entity<SettingsPage> {
        &self.settings_page
    }

    #[cfg(test)]
    pub fn arms_page(&self) -> &Entity<ArmsPage> {
        &self.arms_page
    }

    #[cfg(test)]
    pub fn brain_map(&self) -> &Entity<BrainMap> {
        &self.brain_map
    }

    #[cfg(test)]
    pub fn notes_page(&self) -> &Entity<NotesPage> {
        &self.notes_page
    }

    #[cfg(test)]
    pub fn practice_page(&self) -> &Entity<PracticePage> {
        &self.practice_page
    }

    #[cfg(test)]
    pub fn progress_page(&self) -> &Entity<ProgressPage> {
        &self.progress_page
    }

    #[cfg(test)]
    pub fn repos_page(&self) -> &Entity<ReposPage> {
        &self.repos_page
    }

    #[cfg(test)]
    pub fn bots_page(&self) -> &Entity<BotsPage> {
        &self.bots_page
    }

    #[cfg(test)]
    pub fn schedules_page(&self) -> &Entity<SchedulesPage> {
        &self.schedules_page
    }

    #[cfg(test)]
    pub fn new_session_view(&self) -> &Entity<NewSessionView> {
        &self.new_session_view
    }

    pub fn show(&mut self, what: AppShowParams, cx: &mut Context<Workspace>) {
        match what.about {
            About::Session(session) => self.select(Selection::Session(session), cx),
            About::Bot(bot) => {
                self.select(Selection::Page(Page::Bots), cx);
                self.bots_page.update(cx, |page, cx| page.show(bot, cx));
            }
            About::Schedule(schedule) => {
                self.select(Selection::Page(Page::Schedules), cx);
                let page = &self.schedules_page;
                page.update(cx, |page, cx| page.show(schedule, what.button, cx));
            }
            About::Practice => self.select(Selection::Page(Page::Practice), cx),
        }
    }

    pub fn start_a_flash_round(
        &mut self,
        session: SessionId,
        item: PracticeItem,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.select(Selection::Session(session.clone()), cx);
        self.session_view.update(cx, |view, cx| {
            view.start_a_flash_round(&session, item, window, cx)
        });
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Workspace>) {
        if matches!(&selection, Selection::Session(session) if self.is_deleting(session, cx)) {
            return;
        }
        self.left_for_a_delete = None;
        self.reads_a_file_of = None;
        if selection != Selection::Page(Page::Bots) {
            self.bots_page.update(cx, |page, cx| page.close(cx));
        }
        self.show_or_leave_the_new_session_page(&selection, cx);
        let shown = match &selection {
            Selection::Session(session) => Some(session.clone()),
            Selection::Home | Selection::Page(_) | Selection::Settings => None,
        };
        self.session_view.update(cx, |view, cx| match shown {
            Some(session) => view.show(session, cx),
            None => view.leave(cx),
        });
        if selection != Selection::Settings {
            self.settings_page.update(cx, |page, cx| page.leave(cx));
        }
        self.show_or_leave_the_arms_page(&selection, cx);
        self.brain_map.update(cx, |page, cx| match &selection {
            Selection::Page(Page::BrainMap) => page.open(cx),
            _ => page.close(),
        });
        self.notes_page.update(cx, |page, cx| match &selection {
            Selection::Page(Page::Notes) => page.open(cx),
            _ => page.close(cx),
        });
        self.practice_page.update(cx, |page, cx| match &selection {
            Selection::Page(Page::Practice) => page.open(cx),
            _ => page.close(cx),
        });
        self.repos_page.update(cx, |page, cx| match &selection {
            Selection::Page(Page::Repos) => page.open(cx),
            _ => page.close(),
        });
        if let Selection::Page(Page::Bots) = &selection {
            self.bots_page.update(cx, |page, cx| page.open(cx));
        }
        self.schedules_page.update(cx, |page, cx| match &selection {
            Selection::Page(Page::Schedules) => page.open(cx),
            _ => page.close(cx),
        });
        self.progress_page.update(cx, |page, cx| match &selection {
            Selection::Page(Page::Progress) => page.open(cx),
            _ => page.close(),
        });
        self.selection = selection;
        cx.notify();
    }

    fn says_if_in_front(&self, in_front: bool, cx: &mut App) {
        self.connection
            .update(cx, |connection, cx| connection.set_in_front(in_front, cx));
    }

    fn leave_the_brain_map(
        &mut self,
        event: BrainMapEvent,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match event {
            BrainMapEvent::StartWith { folder, prompt } => {
                self.go_to(Selection::Home, window, cx);
                self.new_session_view.update(cx, |view, cx| {
                    view.start_with(vec![folder], prompt, window, cx);
                });
            }
            BrainMapEvent::OpenInTheEditor { repo, path } => {
                let what = ToClear {
                    repo,
                    path,
                    session: None,
                    skip: None,
                };
                let finding = place::find(&self.connection, &what, cx);
                self.finding_code = cx.spawn_in(window, async move |workspace, cx| {
                    let place = finding.await;
                    workspace
                        .update_in(cx, |workspace, window, cx| {
                            workspace.open_the_file_at(place, window, cx);
                        })
                        .ok();
                });
            }
        }
    }

    fn open_the_file_at(
        &mut self,
        place: CodePlace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.selection != Selection::Page(Page::BrainMap) {
            return;
        }
        match place {
            CodePlace::File { session, path } => {
                self.go_to(Selection::Session(session), window, cx);
                self.session_view
                    .update(cx, |view, cx| view.open_the_file(path, window, cx));
            }
            CodePlace::Folder(folder) => {
                self.go_to(Selection::Home, window, cx);
                self.new_session_view
                    .update(cx, |view, cx| view.use_only(folder, cx));
            }
            CodePlace::Change { .. } | CodePlace::Gone => {}
        }
    }

    fn open_the_code_of(
        &mut self,
        what: ToClear,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let came_from = self.selection.clone();
        let finding = place::find(&self.connection, &what, cx);
        self.finding_code = cx.spawn_in(window, async move |workspace, cx| {
            let place = finding.await;
            workspace
                .update_in(cx, |workspace, window, cx| {
                    if workspace.selection == came_from {
                        workspace.show_the_code(what, place, window, cx);
                    }
                })
                .ok();
        });
    }

    fn show_the_code(
        &mut self,
        what: ToClear,
        place: CodePlace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match place {
            CodePlace::Change { session, worktree } => {
                let path = what.path.clone();
                self.go_to(Selection::Session(session.clone()), window, cx);
                self.session_view.update(cx, |view, cx| {
                    view.ask_what_it_does(session, what, window, cx);
                    view.show_the_change(worktree, path, cx);
                });
            }
            CodePlace::File { session, path } => {
                self.go_to(Selection::Session(session.clone()), window, cx);
                self.session_view.update(cx, |view, cx| {
                    view.ask_what_it_does(session, what, window, cx);
                    view.open_the_file_to_clear(path, window, cx);
                });
            }
            CodePlace::Folder(folder) => {
                self.go_to(Selection::Home, window, cx);
                self.new_session_view
                    .update(cx, |view, cx| view.use_only(folder, cx));
            }
            CodePlace::Gone => {
                let progress = Selection::Page(Page::Progress);
                if self.selection != progress {
                    self.go_to(progress, window, cx);
                }
                self.progress_page
                    .update(cx, |page, cx| page.the_code_is_gone(what, cx));
            }
        }
    }

    fn review_the_repo(&mut self, review: &ReviewTheRepo, cx: &mut Context<Workspace>) {
        self.select(Selection::Session(review.session.clone()), cx);
        let place = ReviewRepoTrust(TrustPlace::Folder(review.folder.clone()));
        self.session_view
            .update(cx, |view, cx| view.review_the_repo(&place, cx));
    }

    fn show_or_leave_the_arms_page(&self, next: &Selection, cx: &mut Context<Workspace>) {
        self.arms_page.update(cx, |page, cx| match next {
            Selection::Page(Page::ArmsAndLoops) => page.open(cx),
            Selection::Session(session) => {
                page.close(cx);
                page.came_from(session.clone());
            }
            Selection::Home | Selection::Page(_) | Selection::Settings => page.close(cx),
        });
    }

    fn show_or_leave_the_new_session_page(&self, next: &Selection, cx: &mut Context<Workspace>) {
        if self.selection == *next {
            return;
        }
        let came_from = match &self.selection {
            Selection::Session(session) => Some(session.clone()),
            Selection::Home | Selection::Page(_) | Selection::Settings => None,
        };
        self.new_session_view.update(cx, |view, cx| match next {
            Selection::Home => view.show(came_from.as_ref(), cx),
            Selection::Page(_) | Selection::Settings | Selection::Session(_) => view.leave(cx),
        });
    }

    pub fn open_session_menu(
        &mut self,
        session: SessionId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.is_deleting(&session, cx) {
            return;
        }
        self.session_menu
            .update(cx, |menu, cx| menu.open(session, position, window, cx));
    }

    fn is_deleting(&self, session: &SessionId, cx: &Context<Workspace>) -> bool {
        self.delete_session.read(cx).is_deleting(session)
    }

    pub fn show_delete_failure(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.delete_session
            .update(cx, |delete, cx| delete.show_failure(session, window, cx));
    }

    fn on_delete_event(
        &mut self,
        event: &DeleteEvent,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match event {
            DeleteEvent::Running(session) => self.leave_for_a_delete(session, cx),
            DeleteEvent::Stays(session) => self.come_back_to(session, cx),
            DeleteEvent::Deleted(session) => self.session_deleted(session, window, cx),
            DeleteEvent::Failed(session) => self.delete_failed(session, window, cx),
            DeleteEvent::SaveAsAFolder(session) => {
                self.leave(Leaving::ScratchFolder(session.clone()), window, cx)
            }
            DeleteEvent::AskAnAgent { source, shown } => {
                let ask = AskAnAgent {
                    source: source.clone(),
                    shown: shown.clone(),
                    folder: None,
                };
                self.ask_an_agent(ask, window, cx)
            }
        }
    }

    fn leave_for_a_delete(&mut self, session: &SessionId, cx: &mut Context<Workspace>) {
        if self.selection == Selection::Session(session.clone()) {
            self.select(Selection::Home, cx);
            self.left_for_a_delete = Some(session.clone());
        }
    }

    fn come_back_to(&mut self, session: &SessionId, cx: &mut Context<Workspace>) {
        if self.left_for_a_delete.as_ref() == Some(session) {
            self.select(Selection::Session(session.clone()), cx);
        }
    }

    fn delete_failed(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let is_in_another = matches!(&self.selection, Selection::Session(one) if one != session);
        let has_a_row = self.connection.read(cx).session(session).is_some();
        if !is_in_another || !has_a_row {
            self.show_delete_failure(session, window, cx);
        }
    }

    pub fn delete_session(
        &mut self,
        session: SessionId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.leave(Leaving::Session(session), window, cx);
    }

    fn session_deleted(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.session_view
            .update(cx, |view, cx| view.forget(session, window, cx));
        if self.selection == Selection::Session(session.clone()) {
            self.select(Selection::Home, cx);
        }
    }

    pub fn new_session(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.go_to(Selection::Home, window, cx);
        self.new_session_view
            .update(cx, |view, cx| view.focus(window, cx));
    }

    fn on_new_session(&mut self, _: &NewSession, window: &mut Window, cx: &mut Context<Workspace>) {
        self.new_session(window, cx);
    }

    fn on_new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Workspace>) {
        let repo = match &self.selection {
            Selection::Session(session) => self.first_repo_of(session, cx),
            Selection::Home | Selection::Page(_) | Selection::Settings => None,
        };
        self.go_to(Selection::Page(Page::Notes), window, cx);
        self.notes_page
            .update(cx, |page, cx| page.new_note(repo, window, cx));
    }

    fn first_repo_of(&self, session: &SessionId, cx: &Context<Workspace>) -> Option<RepoId> {
        let live = self.connection.read(cx).live_sessions();
        let info = live.session(session).map(LiveSession::info)?;
        let folder = info
            .folders
            .iter()
            .find(|folder| !info.is_scratch(folder))?;
        info.newest_repo_of(folder).cloned()
    }

    pub fn open_note(&mut self, note: NoteId, window: &mut Window, cx: &mut Context<Workspace>) {
        self.go_to(Selection::Page(Page::Notes), window, cx);
        self.notes_page
            .update(cx, |page, cx| page.open_the_note(note, window, cx));
    }

    fn copy_selected_text(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Workspace>) {
        let text = TextSelection::selected_text(window, cx);
        if text.is_empty() {
            cx.propagate();
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn start_task(&mut self, task: StartTask, window: &mut Window, cx: &mut Context<Workspace>) {
        let StartTask {
            session,
            prompt,
            agent,
        } = task;
        self.go_to(Selection::Session(session.clone()), window, cx);
        self.session_view.update(cx, |view, cx| {
            view.start_task(session, prompt, agent, window, cx)
        });
    }

    #[cfg(test)]
    pub fn palette(&self) -> Option<&Entity<PaletteView>> {
        self.palette.as_ref().map(|palette| &palette.view)
    }

    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.palette.is_some() {
            self.close_palette(window, cx);
        } else {
            self.open_palette(window, cx);
        }
    }

    pub fn show_only(
        &mut self,
        group: OnlyGroup,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.palette.is_none() {
            self.open_palette(window, cx);
        }
        if let Some(palette) = &self.palette {
            let palette = palette.view.clone();
            palette.update(cx, |palette, cx| palette.show_only(group, window, cx));
        }
    }

    fn has_a_question(&self, cx: &Context<Workspace>) -> bool {
        let pane = self.session_view.read(cx).side_pane().read(cx);
        self.delete_session.read(cx).has_dialog()
            || self.save_question.read(cx).is_asking()
            || self.restart_question.read(cx).is_asking()
            || self.crash_question.read(cx).is_asking()
            || self.agent_catalog.read(cx).is_open()
            || pane.terminal().read(cx).is_asking()
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.has_a_question(cx) {
            return;
        }
        self.session_menu.update(cx, |menu, cx| {
            menu.close(window, cx);
        });
        let terminal_box = self.session_view.read(cx).terminal_box().clone();
        terminal_box.update(cx, |terminal_box, cx| terminal_box.close(window, cx));
        let pane = self.session_view.read(cx).side_pane().clone();
        let terminal = pane.read(cx).terminal().clone();
        terminal.update(cx, |tab, cx| tab.close_menu(window, cx));
        let had_focus = window.focused(cx);
        let connection = self.connection.clone();
        let on_screen = Some(self.on_screen());
        let view = cx.new(|cx| PaletteView::new(connection, on_screen, Place::Overlay, window, cx));
        let events = cx.subscribe_in(&view, window, |workspace, _, event, window, cx| {
            workspace.on_palette_event(event, window, cx)
        });
        self.palette = Some(OpenPalette {
            view,
            had_focus,
            _events: events,
        });
        cx.notify();
    }

    pub fn on_screen(&self) -> OnScreen {
        OnScreen {
            selection: self.selection.clone(),
            session_view: self.session_view.clone(),
        }
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let Some(palette) = self.palette.take() else {
            return;
        };
        palette
            .had_focus
            .unwrap_or_else(|| self.focus_handle.clone())
            .focus(window, cx);
        cx.notify();
    }

    pub fn run_from_the_panel(
        &mut self,
        event: &PaletteEvent,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let runs_an_action = matches!(event, PaletteEvent::RunAction(_));
        if !(runs_an_action && self.has_a_question(cx)) {
            self.on_palette_event(event, window, cx);
        }
    }

    fn on_palette_event(
        &mut self,
        event: &PaletteEvent,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.close_palette(window, cx);
        if let PaletteEvent::OpenSession(session)
        | PaletteEvent::OpenFile(PickedFile { session, .. })
        | PaletteEvent::StartTask { session, .. } = event
            && self.is_deleting(session, cx)
        {
            return;
        }
        match event {
            PaletteEvent::Closed => {}
            PaletteEvent::OpenSettings => self.open_settings(None, window, cx),
            PaletteEvent::OpenSettingsSection(section) => {
                self.open_settings(Some(*section), window, cx)
            }
            PaletteEvent::ChangeShortcut => self.open_settings(Some(Section::General), window, cx),
            PaletteEvent::PickTaskFolder { text } => self.pick_task_folder(text, window, cx),
            PaletteEvent::RunAction(action) => self.run_action((action.0.action)(), window, cx),
            PaletteEvent::OpenPage(page) => self.go_to(Selection::Page(*page), window, cx),
            PaletteEvent::OpenNote(note) => self.open_note(note.clone(), window, cx),
            PaletteEvent::StartATour(area) => {
                let tour = self.brain_map.read(cx).tour_of(&area.repo, &area.path, cx);
                if let Some(tour) = tour {
                    self.leave_the_brain_map(tour, window, cx);
                }
            }
            PaletteEvent::OpenFile(PickedFile { session, path, at }) => {
                self.go_to(Selection::Session(session.clone()), window, cx);
                let file = OpenInEditor {
                    path: path.clone(),
                    at: *at,
                };
                self.session_view
                    .update(cx, |view, cx| view.open_file_once_loaded(file, window, cx));
            }
            PaletteEvent::StartTask { session, prompt } => self.start_task(
                StartTask {
                    session: session.clone(),
                    prompt: prompt.clone(),
                    agent: None,
                },
                window,
                cx,
            ),
            PaletteEvent::OpenSession(session) => {
                self.go_to(Selection::Session(session.clone()), window, cx)
            }
        }
    }

    pub fn open_settings(
        &mut self,
        section: Option<Section>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.has_a_question(cx) {
            return;
        }
        self.go_to(Selection::Settings, window, cx);
        self.settings_page
            .update(cx, |page, cx| page.show(section, window, cx));
    }

    pub fn open_the_agent_catalog(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if !self.has_a_question(cx) {
            self.agent_catalog
                .update(cx, |catalog, cx| catalog.open(window, cx));
        }
    }

    fn sign_in(&mut self, to: &SignIn, window: &mut Window, cx: &mut Context<Workspace>) {
        let last = self.connection.read(cx).sessions().first();
        let Some(session) = last.map(|summary| summary.session.clone()) else {
            return;
        };
        self.go_to(Selection::Session(session), window, cx);
        self.session_view
            .update(cx, |view, cx| view.open_sign_in(to.agent.clone(), None, cx));
    }

    fn pick_task_folder(&mut self, text: &str, window: &mut Window, cx: &mut Context<Workspace>) {
        self.open_palette(window, cx);
        if let Some(palette) = &self.palette {
            palette.view.update(cx, |palette, cx| {
                palette.type_text(text, window, cx);
                palette.pick_task_folder(cx);
            });
        }
    }

    fn go_to(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Workspace>) {
        self.focus_handle.focus(window, cx);
        self.select(selection, cx);
    }

    fn run_action(
        &self,
        action: Box<dyn Action>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if is_for_the_editor(action.as_ref()) {
            let editor = self.session_view.read(cx).editor().clone();
            return editor.update(cx, |editor, cx| {
                editor.run_from_the_palette(action.as_ref(), window, cx)
            });
        }
        let workspace = self.focus_handle.clone();
        window.defer(cx, move |window, cx| {
            workspace.dispatch_action(action.as_ref(), window, cx)
        });
    }

    fn on_add_folder(&mut self, _: &AddFolder, window: &mut Window, cx: &mut Context<Workspace>) {
        match self.selection {
            Selection::Home => self
                .new_session_view
                .update(cx, |view, cx| view.choose_folder(window, cx)),
            Selection::Session(_) => self.session_view.update(cx, |view, cx| view.add_folder(cx)),
            Selection::Page(_) | Selection::Settings => {}
        }
    }

    fn on_set_mode(&mut self, set: &SetMode, _: &mut Window, cx: &mut Context<Workspace>) {
        self.session_view
            .update(cx, |view, cx| view.pick_mode(set.0, cx));
    }

    fn on_open_in_terminal(
        &mut self,
        _: &OpenInTerminal,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let shows_a_session = matches!(self.selection, Selection::Session(_));
        if shows_a_session && self.palette.is_none() && !self.has_a_question(cx) {
            self.session_view
                .update(cx, |view, cx| view.toggle_the_terminal_box(window, cx));
        }
    }

    fn on_stop_session_arms(
        &mut self,
        _: &StopSessionArms,
        _: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.session_view
            .update(cx, |view, cx| view.ask_or_stop_all(cx));
    }

    fn on_delete_shown_session(
        &mut self,
        _: &DeleteShownSession,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if let Selection::Session(session) = self.selection.clone() {
            self.delete_session(session, window, cx);
        }
    }

    pub fn act_on_banner(&mut self, action: BannerAction, cx: &mut Context<Workspace>) {
        match action {
            BannerAction::OpenLoginItems => launch_agent::open_login_items(),
            BannerAction::TryAgain => self
                .connection
                .update(cx, |connection, cx| connection.try_again(cx)),
            BannerAction::StopAllAndRestart => self
                .connection
                .update(cx, |connection, cx| connection.stop_all_and_restart(cx)),
            BannerAction::RestartNow => self
                .connection
                .update(cx, |connection, cx| connection.restart(cx)),
        }
    }

    pub fn ask_an_agent(&mut self, ask: AskAnAgent, window: &Window, cx: &mut Context<Workspace>) {
        if self.asking || self.connection.read(cx).state() != LinkState::Connected {
            return;
        }
        self.asking = true;
        self.show_ask_error(None, cx);
        let params = ErrorAskParams {
            source: ask.source,
            shown: ask.shown,
            folder: ask.folder,
        };
        let asking = self.connection.update(cx, |connection, cx| {
            connection.ask_about_error(params.clone(), cx)
        });
        cx.spawn_in(window, async move |workspace, cx| {
            let asked = asking.await;
            workspace
                .update_in(cx, |workspace, window, cx| {
                    workspace.asked(&params.source, asked, window, cx)
                })
                .ok();
        })
        .detach();
    }

    fn asked(
        &mut self,
        source: &ErrorSource,
        asked: Result<ErrorAskResult, CallError>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let error = match asked {
            Err(CallError::Rpc(error)) if error.code == code::NOT_FOUND => {
                Some(labels::ERROR_GONE.to_string())
            }
            Err(error) => Some(error.to_string()),
            Ok(_) => {
                self.delete_session
                    .update(cx, |delete, cx| delete.asked(source, window, cx));
                None
            }
        };
        self.asking = false;
        self.show_ask_error(error.map(|error| (source.clone(), error)), cx);
    }

    fn show_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<Workspace>,
    ) {
        self.delete_session
            .update(cx, |delete, cx| delete.set_ask_error(error.as_ref(), cx));
        self.settings_page
            .update(cx, |page, cx| page.set_ask_error(error.as_ref(), cx));
        self.arms_page
            .update(cx, |page, cx| page.set_ask_error(error.as_ref(), cx));
        self.repos_page
            .update(cx, |page, cx| page.set_ask_error(error.clone(), cx));
        self.bots_page
            .update(cx, |page, cx| page.set_ask_error(error.clone(), cx));
        self.schedules_page
            .update(cx, |page, cx| page.set_ask_error(error.clone(), cx));
        self.brain_map
            .update(cx, |page, cx| page.set_ask_error(error.clone(), cx));
        self.notes_page
            .update(cx, |page, cx| page.set_ask_error(error.clone(), cx));
        self.session_view
            .update(cx, |view, cx| view.set_ask_error(error, cx));
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Workspace>) {
        let leaving = if self.session_view.read(cx).shows_the_editor(cx) {
            Leaving::Editor
        } else {
            Leaving::Window
        };
        self.leave(leaving, window, cx);
    }

    pub fn leave(&mut self, leaving: Leaving, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.save_question.read(cx).is_asking() {
            return;
        }
        if !leaving.closes_your_notes() || !self.notes_page.read(cx).has_unsaved_text(cx) {
            return self.ask_or_leave(leaving, window, cx);
        }
        let saving = self.save_your_notes(cx);
        self.saving_your_notes = cx.spawn_in(window, async move |workspace, cx| {
            saving.await;
            workspace
                .update_in(cx, |workspace, window, cx| {
                    workspace.ask_or_leave(leaving, window, cx)
                })
                .ok();
        });
    }

    fn save_your_notes(&self, cx: &mut Context<Workspace>) -> Task<()> {
        let saving = self.notes_page.update(cx, |page, cx| page.save_all(cx));
        let waited_enough = cx.background_executor().timer(LONGEST_WAIT_FOR_YOUR_NOTES);
        cx.spawn(async move |_, _| {
            if let Either::Right((_, saving)) = select(saving, waited_enough).await {
                saving.detach();
            }
        })
    }

    fn ask_or_leave(&mut self, leaving: Leaving, window: &mut Window, cx: &mut Context<Workspace>) {
        let unsaved = self.unsaved(&leaving, cx);
        if unsaved.is_empty() {
            return self.left(leaving, window, cx);
        }
        self.close_palette(window, cx);
        window.activate_window();
        cx.activate(true);
        self.save_question.update(cx, |question, cx| {
            question.ask(leaving, unsaved, window, cx)
        });
    }

    fn unsaved(&self, leaving: &Leaving, cx: &Context<Workspace>) -> Unsaved {
        let notes = if leaving.closes_your_notes() {
            self.notes_page.read(cx).unsaved_paths(cx)
        } else {
            Vec::new()
        };
        Unsaved {
            files: self.unsaved_files(leaving, cx),
            notes,
        }
    }

    fn unsaved_files(&self, leaving: &Leaving, cx: &Context<Workspace>) -> Vec<UnsavedFile> {
        let editor = self.session_view.read(cx).editor().read(cx);
        let shown = editor.shown_file().map(|file| file.key.clone());
        let in_the_scratch_folder = match leaving {
            Leaving::ScratchFolder(session) => self.files_in_the_scratch_folder(session, cx),
            _ => Vec::new(),
        };
        let is_left = |key: &FileKey| match leaving {
            Leaving::Editor | Leaving::EditorForAnArm(_) => Some(key) == shown.as_ref(),
            Leaving::EditorForATerminal(here) => key == &here.file,
            Leaving::Session(session) => &key.session == session,
            Leaving::ScratchFolder(_) => in_the_scratch_folder.contains(key),
            Leaving::Window | Leaving::App | Leaving::AppAndArms => true,
        };
        editor
            .unsaved_files()
            .into_iter()
            .filter(|file| is_left(&file.key))
            .collect()
    }

    fn files_in_the_scratch_folder(
        &self,
        session: &SessionId,
        cx: &Context<Workspace>,
    ) -> Vec<FileKey> {
        let live = self.connection.read(cx).live_sessions();
        let info = live.session(session).map(LiveSession::info);
        let Some(scratch) = info.and_then(|info| info.scratch.clone()) else {
            return Vec::new();
        };
        let real_path = fs::canonicalize(&scratch).unwrap_or(scratch);
        let editor = self.session_view.read(cx).editor().read(cx);
        editor.files_in(session, &real_path)
    }

    fn save_as_a_folder(
        &mut self,
        session: SessionId,
        discarded: Vec<FileKey>,
        cx: &mut Context<Workspace>,
    ) {
        let saving = self.connection.update(cx, |connection, cx| {
            connection.save_as_a_folder(session.clone(), cx)
        });
        let in_the_scratch_folder = self.files_in_the_scratch_folder(&session, cx);
        let editor = self.session_view.read(cx).editor().clone();
        cx.spawn(async move |_, cx| {
            if saving.await == Saved::Yes {
                editor.update(cx, |editor, cx| {
                    editor.forget_moved_files(&in_the_scratch_folder, &discarded, cx)
                });
            }
        })
        .detach();
    }

    fn left(&mut self, leaving: Leaving, window: &mut Window, cx: &mut Context<Workspace>) {
        let bots_run = self.reads_a_file_of.take();
        match leaving {
            Leaving::Editor => {
                self.close_the_editor(window, cx);
                if let Some(run) = bots_run {
                    self.go_back_to_the_changes(*run, window, cx);
                }
            }
            Leaving::EditorForATerminal(here) => self.open_a_terminal_for(here, window, cx),
            Leaving::EditorForAnArm(terminal) => self.show_a_terminal(terminal, window, cx),
            Leaving::Window => window.remove_window(),
            Leaving::App => shell::quit_now(cx),
            Leaving::AppAndArms => shell::stop_all_then_quit(cx),
            Leaving::Session(session) => self
                .delete_session
                .update(cx, |delete, cx| delete.start(session, window, cx)),
            Leaving::ScratchFolder(session) => self.save_as_a_folder(session, Vec::new(), cx),
        }
    }

    fn read_a_bots_file(
        &mut self,
        opened: &OpenABotsFile,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.go_to(Selection::Session(opened.run.run.clone()), window, cx);
        self.session_view.update(cx, |view, cx| {
            view.show_only_this_file(opened.file.clone(), window, cx)
        });
        self.reads_a_file_of = Some(opened.run.clone());
    }

    fn go_back_to_the_changes(
        &mut self,
        run: BotRun,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.go_to(Selection::Page(Page::Bots), window, cx);
        self.bots_page
            .update(cx, |page, cx| page.show_the_changes(run, cx));
    }

    fn close_the_editor(&self, window: &mut Window, cx: &mut Context<Workspace>) {
        let editor = self.session_view.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.close(cx));
        self.focus_handle.focus(window, cx);
    }

    fn open_a_terminal_for(
        &self,
        here: NewTerminalHere,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let view = self.session_view.read(cx);
        if !view.editor().read(cx).shows(&here.file) {
            return;
        }
        let pane = view.side_pane().clone();
        self.close_the_editor(window, cx);
        pane.update(cx, |pane, cx| {
            pane.cover(false, cx);
            pane.open_terminal(here.folder, cx);
        });
    }

    fn show_a_terminal(
        &self,
        terminal: TerminalKey,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let view = self.session_view.read(cx);
        let pane = view.side_pane().clone();
        if view.editor().read(cx).is_open() {
            self.close_the_editor(window, cx);
        }
        pane.update(cx, |pane, cx| {
            pane.cover(false, cx);
            pane.show_terminal(terminal, cx);
        });
    }

    fn save_question_answered(
        &mut self,
        answered: &Answered,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let (leaving, files) = (answered.leaving.clone(), &answered.files);
        let editor = self.session_view.read(cx).editor().clone();
        if answered.answer == Answer::DontSave {
            if let Leaving::ScratchFolder(session) = leaving {
                return self.save_as_a_folder(session, files.clone(), cx);
            }
            if !matches!(leaving, Leaving::Session(_)) {
                editor.update(cx, |editor, _| editor.discard(files));
            }
            if leaving.closes_your_notes() {
                self.notes_page.update(cx, |page, cx| page.discard_all(cx));
            }
            return self.left(leaving, window, cx);
        }
        let saving = editor.update(cx, |editor, cx| editor.save_all(files, cx));
        cx.spawn_in(window, async move |workspace, cx| {
            if let Some(file) = saving.await {
                return workspace
                    .update_in(cx, |workspace, window, cx| {
                        workspace.show_file(&file, window, cx)
                    })
                    .ok();
            }
            if leaving.closes_your_notes() {
                let saving = workspace.update(cx, |workspace, cx| workspace.save_your_notes(cx));
                saving.ok()?.await;
            }
            workspace
                .update_in(cx, |workspace, window, cx| {
                    let notes = workspace.notes_page.read(cx);
                    if leaving.closes_your_notes() && notes.has_unsaved_text(cx) {
                        workspace.show_an_unsaved_note(window, cx);
                    } else {
                        workspace.leave(leaving, window, cx);
                    }
                })
                .ok()
        })
        .detach();
    }

    fn show_an_unsaved_note(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.go_to(Selection::Page(Page::Notes), window, cx);
        self.notes_page
            .update(cx, |page, cx| page.show_an_unsaved_note(window, cx));
    }

    fn show_file(&mut self, file: &FileKey, window: &mut Window, cx: &mut Context<Workspace>) {
        self.select(Selection::Session(file.session.clone()), cx);
        let editor = self.session_view.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.show_file(file, window, cx));
    }
}

fn ask_before_the_window_closes(window: &Window, cx: &mut Context<Workspace>) {
    let workspace = cx.weak_entity();
    window.on_window_should_close(cx, move |window, cx| {
        workspace
            .update(cx, |workspace, cx| {
                let has_unsaved_text = !workspace.unsaved(&Leaving::Window, cx).is_empty();
                if has_unsaved_text {
                    workspace.leave(Leaving::Window, window, cx);
                }
                !has_unsaved_text
            })
            .unwrap_or(true)
    });
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Workspace>) -> impl IntoElement {
        let connection = self.connection.read(cx);
        let deletes = self.delete_session.read(cx);
        let sessions = deletes.with_deleting(connection.sessions().to_vec());
        let lines = session_status::lines(connection, cx);
        let arms = connection.status().arms;
        let banner = connection.state().banner();
        let theme = cx.theme();
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .map(focus::moves_everywhere)
            .on_action(cx.listener(Workspace::close_window))
            .on_action(cx.listener(Workspace::copy_selected_text))
            .on_action(cx.listener(Workspace::on_new_session))
            .on_action(cx.listener(Workspace::on_new_note))
            .on_action(cx.listener(Workspace::on_add_folder))
            .on_action(cx.listener(Workspace::on_open_in_terminal))
            .on_action(cx.listener(Workspace::on_set_mode))
            .on_action(cx.listener(Workspace::on_stop_session_arms))
            .on_action(cx.listener(Workspace::on_delete_shown_session))
            .relative()
            .flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(TextSelectionLayer)
            .child(sidebar::render(
                SidebarData {
                    selection: &self.selection,
                    sessions: &sessions,
                    search: &self.search,
                    lines: &lines,
                    deletes,
                    rename: &self.rename_session,
                    arms,
                    ready: self.practice_page.read(cx).ready(),
                    repos: self.connection.read(cx).repos().len(),
                    failed_schedules: self.schedules_page.read(cx).failed(),
                    stuck_bots: self.bots_page.read(cx).stuck(),
                    window,
                },
                cx,
            ))
            .child(main_area::render(
                &self.selection,
                &Views {
                    session: &self.session_view,
                    new_session: &self.new_session_view,
                    settings: &self.settings_page,
                    arms: &self.arms_page,
                    bots: &self.bots_page,
                    brain_map: &self.brain_map,
                    notes: &self.notes_page,
                    practice: &self.practice_page,
                    repos: &self.repos_page,
                    schedules: &self.schedules_page,
                    progress: &self.progress_page,
                },
                banner,
                cx,
            ))
            .child(self.session_menu.clone())
            .child(self.delete_session.clone())
            .child(self.settings_page.read(cx).reset_question().clone())
            .child(self.agent_catalog.clone())
            .child(self.crash_question.clone())
            .child(self.restart_question.clone())
            .child(self.save_question.clone())
            .children(
                self.palette
                    .as_ref()
                    .map(|palette| overlay::render(palette.view.clone(), cx)),
            )
    }
}
