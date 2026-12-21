use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Render, Styled, Subscription, Window, div,
};
use gpui_component::ActiveTheme;
use gpui_component::input::{InputEvent, InputState};
use tako_platform::launch_agent;
use tako_protocol::ask::{ErrorAskParams, ErrorAskResult, ErrorSource, ShownError};
use tako_protocol::types::{SessionId, SessionSummary};
use tako_protocol::{CallError, code};

use crate::actions::{CloseWindow, NewSession};
use crate::connection::Connection;
use crate::link_state::{BannerAction, LinkState};
use crate::pages::Page;
use crate::session_view::{AskAnAgent, SessionView};
use crate::sidebar::{self, SidebarData};
use crate::trust_view::{self, SessionTrust};
use crate::{appearance, labels, main_area};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Home,
    Page(Page),
    Session(SessionId),
}

pub struct Workspace {
    connection: Entity<Connection>,
    selection: Selection,
    session_view: Entity<SessionView>,
    search: Entity<InputState>,
    focus_handle: FocusHandle,
    asking: bool,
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
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH_SESSIONS));
        focus_handle.focus(window, cx);
        let subscriptions = vec![
            cx.observe(&connection, |_, _, cx| cx.notify()),
            cx.subscribe(&session_view, |workspace, _, ask: &AskAnAgent, cx| {
                workspace.ask_an_agent(ask.source.clone(), ask.shown.clone(), cx)
            }),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.observe_window_appearance(window, |_, _, cx| appearance::follow_macos(cx)),
        ];
        Workspace {
            connection,
            selection: Selection::Home,
            session_view,
            search,
            focus_handle,
            asking: false,
            _subscriptions: subscriptions,
        }
    }

    #[cfg(test)]
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    #[cfg(test)]
    pub fn session_view(&self) -> &Entity<SessionView> {
        &self.session_view
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Workspace>) {
        if let Selection::Session(session) = &selection {
            let session = session.clone();
            self.session_view
                .update(cx, |view, cx| view.show(session, cx));
        }
        self.selection = selection;
        cx.notify();
    }

    pub fn new_session(&mut self, cx: &mut Context<Workspace>) {
        self.select(Selection::Home, cx);
    }

    fn on_new_session(&mut self, _: &NewSession, _: &mut Window, cx: &mut Context<Workspace>) {
        self.new_session(cx);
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

    pub fn trust_repo(&mut self, folder: PathBuf, cx: &mut Context<Workspace>) {
        self.connection
            .update(cx, |connection, cx| connection.trust_repo(folder, cx));
    }

    pub fn put_off_trust(&mut self, folder: &Path, cx: &mut Context<Workspace>) {
        self.connection
            .update(cx, |connection, cx| connection.put_off_trust(folder, cx));
    }

    pub fn review_trust(&mut self, folder: &Path, cx: &mut Context<Workspace>) {
        self.connection
            .update(cx, |connection, cx| connection.review_trust(folder, cx));
    }

    pub fn ask_an_agent(
        &mut self,
        source: ErrorSource,
        shown: ShownError,
        cx: &mut Context<Workspace>,
    ) {
        if self.asking || self.connection.read(cx).state() != LinkState::Connected {
            return;
        }
        self.asking = true;
        self.show_ask_error(None, cx);
        let params = ErrorAskParams {
            source,
            shown,
            folder: None,
        };
        self.send_ask(params, cx);
    }

    fn send_ask(&mut self, params: ErrorAskParams, cx: &mut Context<Workspace>) {
        let asking = self.connection.update(cx, |connection, cx| {
            connection.ask_about_error(params.clone(), cx)
        });
        cx.spawn(async move |workspace, cx| {
            let asked = asking.await;
            workspace
                .update(cx, |workspace, cx| workspace.asked(params, asked, cx))
                .ok();
        })
        .detach();
    }

    fn asked(
        &mut self,
        params: ErrorAskParams,
        asked: Result<ErrorAskResult, CallError>,
        cx: &mut Context<Workspace>,
    ) {
        let error = match asked {
            Err(CallError::Rpc(error)) if error.code == code::NO_FOLDER => {
                return self.pick_ask_folder(params, cx);
            }
            Err(CallError::Rpc(error)) if error.code == code::NOT_FOUND => {
                Some(labels::ERROR_GONE.to_string())
            }
            Err(error) => Some(error.to_string()),
            Ok(_) => None,
        };
        self.asking = false;
        self.show_ask_error(error.map(|error| (params.source, error)), cx);
    }

    fn pick_ask_folder(&mut self, params: ErrorAskParams, cx: &mut Context<Workspace>) {
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(labels::FOLDER_FOR_THE_ERROR.into()),
        });
        cx.spawn(async move |workspace, cx| {
            let picked = match picking.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Ok(None),
            };
            workspace
                .update(cx, |workspace, cx| {
                    workspace.ask_folder_picked(params, picked, cx)
                })
                .ok();
        })
        .detach();
    }

    fn ask_folder_picked(
        &mut self,
        params: ErrorAskParams,
        picked: Result<Option<PathBuf>, String>,
        cx: &mut Context<Workspace>,
    ) {
        match picked {
            Ok(Some(folder)) => self.send_ask(
                ErrorAskParams {
                    folder: Some(folder),
                    ..params
                },
                cx,
            ),
            Ok(None) => self.asking = false,
            Err(error) => {
                self.asking = false;
                self.show_ask_error(Some((params.source, error)), cx);
            }
        }
    }

    fn show_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<Workspace>,
    ) {
        self.session_view
            .update(cx, |view, cx| view.set_ask_error(error, cx));
    }

    fn session_trust(&self, cx: &Context<Workspace>) -> Option<SessionTrust> {
        let Selection::Session(session) = &self.selection else {
            return None;
        };
        let connection = self.connection.read(cx);
        let folders = &connection.session(session)?.folders;
        trust_view::session_trust(connection.trust_views(), folders)
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, _: &mut Context<Workspace>) {
        window.remove_window();
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Workspace>) -> impl IntoElement {
        let connection = self.connection.read(cx);
        let sessions = connection.sessions().to_vec();
        let asking = asking_lines(&sessions, connection);
        let arms = connection.status().arms;
        let banner = connection.state().banner();
        let trust = self.session_trust(cx);
        let theme = cx.theme();
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Workspace::close_window))
            .on_action(cx.listener(Workspace::on_new_session))
            .flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(sidebar::render(
                SidebarData {
                    selection: &self.selection,
                    sessions: &sessions,
                    search: &self.search,
                    asking: &asking,
                    arms,
                },
                cx,
            ))
            .child(main_area::render(
                &self.selection,
                &self.session_view,
                banner,
                trust.as_ref(),
                cx,
            ))
    }
}

fn asking_lines(
    sessions: &[SessionSummary],
    connection: &Connection,
) -> BTreeMap<SessionId, String> {
    let live = connection.live_sessions();
    sessions
        .iter()
        .filter_map(|summary| {
            let asked = live.prompts(&summary.session).next()?;
            Some((
                summary.session.clone(),
                labels::prompt_meta(&asked.arm, &asked.tool_call),
            ))
        })
        .collect()
}
