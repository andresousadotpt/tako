pub mod card;
mod dialog;

use gpui::{AppContext, Context, Entity, FocusHandle, Focusable, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};

use crate::connection::Connection;
use crate::labels::agent_catalog as labels;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenTheCatalog;

struct Open {
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
    shows_all: bool,
}

pub struct AgentCatalogDialog {
    connection: Entity<Connection>,
    search: Entity<InputState>,
    open: Option<Open>,
    _subscriptions: Vec<Subscription>,
}

impl AgentCatalogDialog {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<AgentCatalogDialog>,
    ) -> AgentCatalogDialog {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(labels::search(0)));
        let subscriptions = vec![
            cx.observe_in(&connection, window, |dialog, _, window, cx| {
                dialog.count_the_agents(window, cx);
                cx.notify();
            }),
            cx.subscribe(&search, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        AgentCatalogDialog {
            connection,
            search,
            open: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<AgentCatalogDialog>) {
        let focus_before = window.focused(cx);
        self.search.update(cx, |search, cx| {
            search.set_value("", window, cx);
            search.focus(window, cx);
        });
        self.open = Some(Open {
            focus: cx.focus_handle(),
            focus_before,
            shows_all: false,
        });
        self.read_again(cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<AgentCatalogDialog>) {
        let open = self.open.take();
        if let Some(before) = open.and_then(|open| open.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn read_again(&self, cx: &mut Context<AgentCatalogDialog>) {
        self.connection
            .update(cx, |connection, cx| connection.read_the_catalog(cx));
    }

    fn show_all(&mut self, cx: &mut Context<AgentCatalogDialog>) {
        if let Some(open) = &mut self.open {
            open.shows_all = true;
            cx.notify();
        }
    }

    fn count_the_agents(&self, window: &mut Window, cx: &mut Context<AgentCatalogDialog>) {
        let agents = self.connection.read(cx).catalog().agents().len();
        self.search.update(cx, |search, cx| {
            search.set_placeholder(labels::search(agents), window, cx)
        });
    }
}

impl Focusable for AgentCatalogDialog {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}
