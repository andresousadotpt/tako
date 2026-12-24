use gpui::{
    Anchor, AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Point, Render, Stateful,
    StatefulInteractiveElement, Styled, Subscription, Window, anchored, deferred, div, px,
};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::delete_session::has_a_busy_arm;
use crate::delete_session::question::{DELETE_SESSION, STOP_ITS_ARMS_FIRST};
use crate::labels::RENAME;
use crate::parts::menu::menu_box;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 180.;
const WINDOW_MARGIN: f32 = 8.;
const PRIORITY: usize = 200;

pub struct DeletePicked(pub SessionId);

impl EventEmitter<DeletePicked> for SessionMenu {}

pub struct RenamePicked(pub SessionId);

impl EventEmitter<RenamePicked> for SessionMenu {}

struct Open {
    session: SessionId,
    position: Point<Pixels>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

pub struct SessionMenu {
    connection: Entity<Connection>,
    open: Option<Open>,
    _subscription: Subscription,
}

impl SessionMenu {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<SessionMenu>) -> SessionMenu {
        let subscription = cx.observe(&connection, |_, _, cx| cx.notify());
        SessionMenu {
            connection,
            open: None,
            _subscription: subscription,
        }
    }

    pub fn open(
        &mut self,
        session: SessionId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<SessionMenu>,
    ) {
        self.connection
            .update(cx, |connection, cx| {
                connection.load_session(session.clone(), cx)
            })
            .detach();
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.open = Some(Open {
            session,
            position,
            focus,
            focus_before,
        });
        cx.notify();
    }

    pub fn close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SessionMenu>,
    ) -> Option<SessionId> {
        let open = self.open.take()?;
        if let Some(before) = &open.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        Some(open.session)
    }

    fn pick_rename(&mut self, window: &mut Window, cx: &mut Context<SessionMenu>) {
        if let Some(session) = self.close(window, cx) {
            cx.emit(RenamePicked(session));
        }
    }

    fn pick_delete(&mut self, window: &mut Window, cx: &mut Context<SessionMenu>) {
        if let Some(session) = self.close(window, cx) {
            cx.emit(DeletePicked(session));
        }
    }

    fn menu(&self, open: &Open, cx: &Context<SessionMenu>) -> AnyElement {
        let is_busy = has_a_busy_arm(self.connection.read(cx), &open.session);
        let menu = menu_box("session-menu", WIDTH, cx)
            .track_focus(&open.focus)
            .on_key_down(cx.listener(|menu, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    menu.close(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|menu, _, window, cx| {
                menu.close(window, cx);
            }))
            .gap(px(2.))
            .child(rename_row(cx))
            .child(if is_busy {
                busy_row(cx)
            } else {
                delete_row(cx)
            });
        deferred(
            anchored()
                .position(open.position)
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(WINDOW_MARGIN))
                .child(menu),
        )
        .with_priority(PRIORITY)
        .into_any_element()
    }
}

fn row(id: &'static str, cx: &App) -> Stateful<Div> {
    let hover = hsla(cx.palette().fill);
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .px_2()
        .py(px(7.))
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
}

fn rename_row(cx: &Context<SessionMenu>) -> AnyElement {
    row("rename-session", cx)
        .text_color(hsla(cx.palette().text))
        .on_click(cx.listener(|menu, _, window, cx| menu.pick_rename(window, cx)))
        .child(RENAME)
        .into_any_element()
}

fn delete_row(cx: &Context<SessionMenu>) -> AnyElement {
    row("delete-session", cx)
        .text_color(hsla(cx.palette().error))
        .on_click(cx.listener(|menu, _, window, cx| menu.pick_delete(window, cx)))
        .child(DELETE_SESSION)
        .into_any_element()
}

fn busy_row(cx: &Context<SessionMenu>) -> AnyElement {
    let palette = cx.palette();
    div()
        .debug_selector(|| "delete-session-busy".to_string())
        .flex()
        .flex_col()
        .gap(px(2.))
        .px_2()
        .py(px(7.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.faint))
        .child(DELETE_SESSION)
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(STOP_ITS_ARMS_FIRST),
        )
        .into_any_element()
}

impl Render for SessionMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SessionMenu>) -> impl IntoElement {
        div()
            .absolute()
            .children(self.open.as_ref().map(|open| self.menu(open, cx)))
    }
}
