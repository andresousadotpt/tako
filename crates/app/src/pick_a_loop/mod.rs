use std::path::PathBuf;

use gpui::{
    Anchor, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, SharedString, Stateful, Styled, Subscription, Window, div,
};
use tako_protocol::CallError;
use tako_protocol::loop_file::LoopFile;
use tako_protocol::types::SessionId;

pub use self::choices::loops_for_a_bot;
use self::choices::{Choice, choices};
use crate::connection::Connection;
use crate::parts::menu::{opens_a_menu, under_the_control};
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
}

impl LoopMenu {
    pub fn new(connection: Entity<Connection>) -> LoopMenu {
        LoopMenu {
            connection,
            session: None,
            open: None,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<LoopMenu>) {
        if self.session != session {
            self.session = session;
            self.open = None;
            cx.notify();
        }
    }

    fn toggle(
        &mut self,
        place: MenuPlace,
        runs: String,
        window: &mut Window,
        cx: &mut Context<LoopMenu>,
    ) {
        if self.open.is_some() {
            self.close(window, cx);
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
    let shown = menu.read(cx).under(place);
    let (opened, closed) = (menu.clone(), menu.clone());
    let runs = runs.to_string();
    let control = opens_a_menu(
        control,
        shown.is_some(),
        move |_, window, cx| {
            opened.update(cx, |menu, cx| menu.toggle(place, runs.clone(), window, cx));
        },
        move |_, window, cx| closed.update(cx, |menu, cx| menu.close(window, cx)),
    );
    div().relative().flex_none().child(control).children(shown)
}
