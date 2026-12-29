use std::mem;
use std::path::PathBuf;

use gpui::{
    Anchor, AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use tako_protocol::CallError;
use tako_protocol::loop_file::LoopFile;
use tako_protocol::types::SessionId;

use self::choices::{Choice, choices};
use crate::connection::Connection;
use crate::parts::menu::under_the_control;
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

pub mod cant_start;
mod choices;

const MENU_WIDTH: f32 = 216.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPlace {
    LoopLine,
    LoopPanel,
    EveryArmIsOff,
    CantStart,
}

pub enum LoopMenuEvent {
    Picked { place: MenuPlace, name: String },
    Failed(CallError),
}

impl EventEmitter<LoopMenuEvent> for LoopMenu {}

struct OpenMenu {
    place: MenuPlace,
    names: Vec<String>,
    view: Entity<ChoiceMenu>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

pub struct LoopMenu {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    open: Option<OpenMenu>,
    pressed_while_open: bool,
}

impl LoopMenu {
    pub fn new(connection: Entity<Connection>) -> LoopMenu {
        LoopMenu {
            connection,
            session: None,
            open: None,
            pressed_while_open: false,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<LoopMenu>) {
        if self.session != session {
            self.session = session;
            self.open = None;
            cx.notify();
        }
    }

    fn pressed(&mut self, place: MenuPlace) {
        self.pressed_while_open = self.open.as_ref().is_some_and(|open| open.place == place);
    }

    fn clicked(
        &mut self,
        click: &ClickEvent,
        place: MenuPlace,
        runs: String,
        window: &mut Window,
        cx: &mut Context<LoopMenu>,
    ) {
        let press_closed_it = mem::take(&mut self.pressed_while_open);
        if press_closed_it && matches!(click, ClickEvent::Mouse(_)) {
            return;
        }
        let session = self.session.clone();
        let folders = self.folders(cx);
        let listing = self.connection.update(cx, |connection, cx| {
            connection.list_loops(folders.clone(), cx)
        });
        cx.spawn_in(window, async move |menu, cx| {
            let listed = listing.await;
            menu.update_in(cx, |menu, window, cx| {
                if menu.session != session {
                    return;
                }
                match listed {
                    Ok(loops) => menu.open(place, &runs, &loops.files, &folders, window, cx),
                    Err(error) => cx.emit(LoopMenuEvent::Failed(error)),
                }
            })
            .ok();
        })
        .detach();
    }

    fn open(
        &mut self,
        place: MenuPlace,
        runs: &str,
        files: &[LoopFile],
        folders: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<LoopMenu>,
    ) {
        let choices = choices(files, folders, cx);
        let picked = choices.iter().position(|choice| choice.name == runs);
        let (names, labels): (Vec<String>, Vec<SharedString>) = choices
            .into_iter()
            .map(|Choice { name, label }| (name, SharedString::from(label)))
            .unzip();
        let view = cx.new(|cx| {
            ChoiceMenu::new(labels, picked, MenuKind::Plain, window, cx).with_width(MENU_WIDTH)
        });
        let focus_before = window.focused(cx);
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |menu, _, event, window, cx| match event {
            MenuEvent::Picked(choice) => menu.picked(*choice, window, cx),
            MenuEvent::Closed => menu.close(window, cx),
        });
        self.open = Some(OpenMenu {
            place,
            names,
            view,
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    fn picked(&mut self, choice: usize, window: &mut Window, cx: &mut Context<LoopMenu>) {
        let picked = self
            .open
            .as_ref()
            .and_then(|open| Some((open.place, open.names.get(choice)?.clone())));
        self.close(window, cx);
        if let Some((place, name)) = picked {
            cx.emit(LoopMenuEvent::Picked { place, name });
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<LoopMenu>) {
        if let Some(open) = self.open.take() {
            if let Some(before) = &open.focus_before {
                before.focus(window, cx);
            }
            cx.notify();
        }
    }

    fn folders(&self, cx: &Context<LoopMenu>) -> Vec<PathBuf> {
        self.session
            .as_ref()
            .and_then(|session| self.connection.read(cx).session(session))
            .map(|summary| summary.folders.clone())
            .unwrap_or_default()
    }

    fn under(&self, place: MenuPlace) -> Option<Div> {
        let open = self.open.as_ref().filter(|open| open.place == place)?;
        Some(under_the_control(open.view.clone(), Anchor::TopRight))
    }
}

pub fn opens_the_menu(
    control: Stateful<Div>,
    menu: &Entity<LoopMenu>,
    place: MenuPlace,
    runs: &str,
    cx: &gpui::App,
) -> impl IntoElement + use<> {
    let pressed = menu.clone();
    let clicked = menu.clone();
    let runs = runs.to_string();
    div()
        .relative()
        .flex_none()
        .capture_any_mouse_down(move |_, _, cx| {
            pressed.update(cx, |menu, _| menu.pressed(place));
        })
        .child(control.on_click(move |click, window, cx| {
            clicked.update(cx, |menu, cx| {
                menu.clicked(click, place, runs.clone(), window, cx)
            });
        }))
        .children(menu.read(cx).under(place))
}
