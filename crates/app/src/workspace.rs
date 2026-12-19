use gpui::{
    Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div,
};
use gpui_component::ActiveTheme;
use tako_platform::launch_agent;
use tako_protocol::types::SessionId;

use crate::actions::CloseWindow;
use crate::connection::Connection;
use crate::link_state::BannerAction;
use crate::pages::Page;
use crate::{appearance, main_area, sidebar};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Home,
    Page(Page),
    Session(SessionId),
}

pub struct Workspace {
    connection: Entity<Connection>,
    selection: Selection,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Workspace {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let subscriptions = vec![
            cx.observe(&connection, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| appearance::follow_macos(cx)),
        ];
        Workspace {
            connection,
            selection: Selection::Home,
            focus_handle,
            _subscriptions: subscriptions,
        }
    }

    #[cfg(test)]
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Workspace>) {
        self.selection = selection;
        cx.notify();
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

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, _: &mut Context<Workspace>) {
        window.remove_window();
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Workspace>) -> impl IntoElement {
        let connection = self.connection.read(cx);
        let sessions = connection.sessions().to_vec();
        let arms = connection.status().arms;
        let banner = connection.state().banner();
        let theme = cx.theme();
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Workspace::close_window))
            .flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(sidebar::render(&self.selection, &sessions, arms, cx))
            .child(main_area::render(&self.selection, &sessions, banner, cx))
    }
}
