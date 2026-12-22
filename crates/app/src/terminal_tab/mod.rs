mod attachment;
mod bands;
mod fit;
mod keys;
mod menu;
mod places;
mod question;
mod row;
pub mod speed;
mod view;
mod who_copied;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    Window, div, px,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_app::terminal::{ListedTerminal, TerminalKey};
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::session::SessionInfo;
use tako_protocol::terminal::{CantStartShellData, GridSize, TerminalOpenParams, TerminalStart};
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};

use self::attachment::Attachment;
use self::menu::{ButtonPlaces, MenuKind, OpenMenu};
use self::question::{Asking, Question};
pub use self::view::{KEY_CONTEXT, TerminalView};
use self::who_copied::NamingWhoCopied;
use crate::actions::ClearTerminal;
use crate::connection::Connection;
use crate::labels;
use crate::link_state::LinkState;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dropdown::CHEVRON;
use crate::session_view::AskAnAgent;
use crate::sessions::folder_name;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIZE_BEFORE_LAYOUT: GridSize = GridSize {
    columns: 80,
    rows: 24,
    cell_width: 7,
    cell_height: 18,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum ItemKey {
    Terminal(TerminalKey),
    FailedStart(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FailedStart {
    number: u32,
    folder: PathBuf,
    title: String,
    message: String,
    at: Timestamp,
}

#[derive(Default)]
struct Room {
    picked: Option<ItemKey>,
    failed_starts: Vec<FailedStart>,
    notice: Option<String>,
}

impl EventEmitter<AskAnAgent> for TerminalTab {}

pub struct TerminalTab {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    is_shown: bool,
    listed: Option<(SessionId, u64)>,
    rooms: BTreeMap<SessionId, Room>,
    attachment: Option<Attachment>,
    kept_views: HashMap<TerminalKey, Entity<TerminalView>>,
    last_size: GridSize,
    told_size: Option<(TerminalKey, GridSize)>,
    resizing: Option<Task<()>>,
    asking: Option<Asking>,
    menu: Option<OpenMenu>,
    button_places: ButtonPlaces,
    hovered: Option<ItemKey>,
    ask_error: Option<String>,
    is_opening: bool,
    naming_who_copied: Option<NamingWhoCopied>,
    next_number: u32,
    wants_focus: Option<FocusHandle>,
    _subscription: Subscription,
}

impl TerminalTab {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<TerminalTab>) -> TerminalTab {
        let subscription = cx.observe(&connection, |tab, _, cx| tab.sync(cx));
        TerminalTab {
            connection,
            session: None,
            is_shown: false,
            listed: None,
            rooms: BTreeMap::new(),
            attachment: None,
            kept_views: HashMap::new(),
            last_size: SIZE_BEFORE_LAYOUT,
            told_size: None,
            resizing: None,
            asking: None,
            menu: None,
            button_places: ButtonPlaces::default(),
            hovered: None,
            ask_error: None,
            is_opening: false,
            naming_who_copied: None,
            next_number: 0,
            wants_focus: None,
            _subscription: subscription,
        }
    }

    pub fn shown_alone(
        connection: Entity<Connection>,
        session: SessionId,
        cx: &mut Context<TerminalTab>,
    ) -> TerminalTab {
        let mut tab = TerminalTab::new(connection, cx);
        tab.show_session(Some(session), cx);
        tab.set_shown(true, cx);
        tab
    }

    pub fn show_session(&mut self, session: Option<SessionId>, cx: &mut Context<TerminalTab>) {
        if self.session == session {
            return;
        }
        self.leave();
        self.session = session;
        self.ask_error = None;
        self.sync(cx);
    }

    pub fn set_shown(&mut self, is_shown: bool, cx: &mut Context<TerminalTab>) {
        if self.is_shown == is_shown {
            return;
        }
        self.is_shown = is_shown;
        if is_shown {
            self.sync(cx);
        } else {
            self.leave();
        }
    }

    fn leave(&mut self) {
        self.detach();
        self.asking = None;
        self.menu = None;
        self.hovered = None;
    }

    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    pub fn focus_terminal(&mut self, cx: &mut Context<TerminalTab>) {
        if let Some(attachment) = &self.attachment {
            self.wants_focus = Some(attachment.view.read(cx).focus_handle().clone());
            cx.notify();
        }
    }

    pub fn has_terminals(&self, cx: &App) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        let failed = self.rooms.get(session).map(|room| &room.failed_starts);
        !self.connection.read(cx).terminals().of(session).is_empty()
            || failed.is_some_and(|failed| !failed.is_empty())
    }

    #[cfg(test)]
    pub fn picked_view(&self) -> Option<&Entity<TerminalView>> {
        self.attachment.as_ref().map(|attachment| &attachment.view)
    }

    fn sync(&mut self, cx: &mut Context<TerminalTab>) {
        self.list(cx);
        self.forget_the_question_about_a_gone_terminal(cx);
        self.follow_picked(cx);
        cx.notify();
    }

    fn list(&mut self, cx: &mut Context<TerminalTab>) {
        let connection = self.connection.read(cx);
        let (Some(session), LinkState::Connected) = (&self.session, connection.state()) else {
            return;
        };
        let wanted = (session.clone(), connection.generation());
        if self.listed.as_ref() == Some(&wanted) {
            return;
        }
        let session = session.clone();
        self.listed = Some(wanted);
        self.connection
            .update(cx, |connection, cx| connection.list_terminals(session, cx))
            .detach();
    }

    fn terminals<'a>(&self, cx: &'a Context<TerminalTab>) -> &'a [ListedTerminal] {
        let connection = self.connection.read(cx);
        self.session
            .as_ref()
            .map_or(&[], |session| connection.terminals().of(session))
    }

    fn info<'a>(&self, cx: &'a Context<TerminalTab>) -> Option<&'a SessionInfo> {
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(self.session.as_ref()?)?;
        Some(live.info())
    }

    fn room(&self) -> Option<&Room> {
        self.rooms.get(self.session.as_ref()?)
    }

    fn change_room(&mut self, change: impl FnOnce(&mut Room)) {
        if let Some(session) = &self.session {
            change(self.rooms.entry(session.clone()).or_default());
        }
    }

    fn failed_starts(&self) -> &[FailedStart] {
        self.room().map_or(&[], |room| &room.failed_starts)
    }

    fn items(&self, cx: &Context<TerminalTab>) -> Vec<ItemKey> {
        let terminals = self
            .terminals(cx)
            .iter()
            .map(|listed| ItemKey::Terminal(listed.key.clone()));
        let failed = self
            .failed_starts()
            .iter()
            .map(|failed| ItemKey::FailedStart(failed.number));
        terminals.chain(failed).collect()
    }

    fn picked(&self, cx: &Context<TerminalTab>) -> Option<ItemKey> {
        let items = self.items(cx);
        let picked = self.room().and_then(|room| room.picked.as_ref());
        items
            .iter()
            .find(|item| Some(*item) == picked)
            .or(items.last())
            .cloned()
    }

    fn picked_terminal(&self, cx: &Context<TerminalTab>) -> Option<ListedTerminal> {
        let ItemKey::Terminal(key) = self.picked(cx)? else {
            return None;
        };
        self.terminals(cx)
            .iter()
            .find(|listed| listed.key == key)
            .cloned()
    }

    fn picked_failed_start(&self, cx: &Context<TerminalTab>) -> Option<&FailedStart> {
        let ItemKey::FailedStart(number) = self.picked(cx)? else {
            return None;
        };
        self.failed_starts()
            .iter()
            .find(|failed| failed.number == number)
    }

    fn pick(&mut self, item: ItemKey, cx: &mut Context<TerminalTab>) {
        self.ask_error = None;
        self.change_room(|room| {
            room.picked = Some(item);
            room.notice = None;
        });
        self.follow_picked(cx);
        self.focus_terminal(cx);
        cx.notify();
    }

    pub fn open(&mut self, folder: PathBuf, cx: &mut Context<TerminalTab>) {
        let Some(session) = self.session.clone().filter(|_| !self.is_opening) else {
            return;
        };
        self.is_opening = true;
        self.change_room(|room| room.notice = None);
        let params = TerminalOpenParams {
            session: session.clone(),
            size: self.last_size,
            start: TerminalStart::Shell {
                folder: folder.clone(),
            },
        };
        let opening = self
            .connection
            .update(cx, |connection, cx| connection.open_terminal(params, cx));
        cx.spawn(async move |tab, cx| {
            let opened = opening.await;
            tab.update(cx, |tab, cx| tab.opened(&session, folder, opened, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn opened(
        &mut self,
        session: &SessionId,
        folder: PathBuf,
        opened: Result<TerminalKey, CallError>,
        cx: &mut Context<TerminalTab>,
    ) {
        self.is_opening = false;
        let room = self.rooms.entry(session.clone()).or_default();
        let picked = match opened {
            Ok(key) => ItemKey::Terminal(key),
            Err(error) => match shell_that_cant_start(&error) {
                Some(data) => {
                    self.next_number += 1;
                    room.failed_starts.push(FailedStart {
                        number: self.next_number,
                        folder,
                        title: folder_name(&data.command),
                        message: error.to_string(),
                        at: Timestamp::now(),
                    });
                    ItemKey::FailedStart(self.next_number)
                }
                None => {
                    room.notice = Some(error.to_string());
                    return cx.notify();
                }
            },
        };
        room.picked = Some(picked.clone());
        if self.session.as_ref() == Some(session) {
            self.pick(picked, cx);
        }
    }

    fn close_or_ask(&mut self, item: &ItemKey, cx: &mut Context<TerminalTab>) {
        let (ItemKey::Terminal(key), Some(session)) = (item, self.session.clone()) else {
            return self.close(item, cx);
        };
        if self.running(key, cx).is_none() {
            return self.close(item, cx);
        }
        let key = key.clone();
        let listing = self.connection.update(cx, |connection, cx| {
            connection.list_terminals(session.clone(), cx)
        });
        cx.spawn(async move |tab, cx| {
            let listed = listing.await;
            tab.update(cx, |tab, cx| {
                if tab.is_shown && tab.session.as_ref() == Some(&session) {
                    tab.close_or_ask_about(key, listed, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn close_or_ask_about(
        &mut self,
        key: TerminalKey,
        listed: Result<(), CallError>,
        cx: &mut Context<TerminalTab>,
    ) {
        if let Err(error) = listed {
            self.change_room(|room| room.notice = Some(error.to_string()));
            return cx.notify();
        }
        let program = self
            .running(&key, cx)
            .and_then(|listed| listed.terminal.program.clone());
        match program {
            Some(program) => self.ask(Question::Close { key, program }, cx),
            None => self.close(&ItemKey::Terminal(key), cx),
        }
    }

    fn running<'a>(
        &self,
        key: &TerminalKey,
        cx: &'a Context<TerminalTab>,
    ) -> Option<&'a ListedTerminal> {
        self.terminals(cx)
            .iter()
            .find(|listed| &listed.key == key && listed.runs())
    }

    fn close(&mut self, item: &ItemKey, cx: &mut Context<TerminalTab>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if self.picked(cx).as_ref() == Some(item) {
            let next = next_to(&self.items(cx), item);
            self.change_room(|room| room.picked = next);
        }
        self.change_room(|room| room.notice = None);
        match item {
            ItemKey::Terminal(key) => {
                self.kept_views.remove(key);
                let key = key.clone();
                self.connection.update(cx, |connection, cx| {
                    connection.close_terminal(session, key, cx)
                });
            }
            ItemKey::FailedStart(number) => {
                self.change_room(|room| {
                    room.failed_starts.retain(|failed| failed.number != *number)
                });
            }
        }
        self.ask_error = None;
        self.follow_picked(cx);
        self.focus_terminal(cx);
        cx.notify();
    }

    fn close_what_the_crash_ended(&mut self, cx: &mut Context<TerminalTab>) {
        let ended: Vec<ItemKey> = self
            .terminals(cx)
            .iter()
            .filter(|listed| listed.ended_in_a_crash())
            .map(|listed| ItemKey::Terminal(listed.key.clone()))
            .collect();
        for item in ended {
            self.close(&item, cx);
        }
    }

    fn on_clear(&mut self, _: &ClearTerminal, _: &mut Window, cx: &mut Context<TerminalTab>) {
        if let Some(listed) = self.picked_terminal(cx).filter(ListedTerminal::runs) {
            self.connection.update(cx, |connection, cx| {
                connection.clear_terminal(listed.key.terminal, cx)
            });
        }
    }

    fn ask_about(
        &self,
        folder: PathBuf,
        message: String,
        at: Timestamp,
        cx: &mut Context<TerminalTab>,
    ) {
        let Some(session) = self.session.clone() else {
            return;
        };
        cx.emit(AskAnAgent {
            folder: None,
            source: ErrorSource::Terminal { session, folder },
            shown: ShownError {
                message,
                output: String::new(),
                at: labels::in_your_time(&at.to_string(), &TimeZone::system()),
            },
        });
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<TerminalTab>,
    ) {
        self.ask_error = error.and_then(|(source, error)| match source {
            ErrorSource::Terminal { .. } => Some(error.clone()),
            ErrorSource::Arm { .. }
            | ErrorSource::File { .. }
            | ErrorSource::Worktree { .. }
            | ErrorSource::Delete { .. } => None,
        });
        cx.notify();
    }

    fn no_terminal(&self, cx: &Context<TerminalTab>) -> AnyElement {
        let palette = cx.palette();
        let folder = self.info(cx).and_then(|info| info.folders.first().cloned());
        div()
            .debug_selector(|| "no-terminal".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_start()
            .px(px(24.))
            .pt(px(56.))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_size(px(16.))
                    .line_height(px(19.))
                    .text_color(hsla(palette.text))
                    .child(labels::NO_TERMINAL),
            )
            .child(
                div()
                    .pt(px(9.))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::NO_TERMINAL_MEANS),
            )
            .children(folder.map(|folder| {
                div()
                    .flex()
                    .gap_2()
                    .pt(px(26.))
                    .child(self.first_button(folder, cx))
                    .children(self.has_other_folders(cx).then(|| self.other_folders(cx)))
            }))
            .into_any_element()
    }

    fn first_button(&self, folder: PathBuf, cx: &Context<TerminalTab>) -> impl IntoElement {
        let label = labels::new_terminal_in(&folder_name(&folder));
        let kind = if self.is_opening {
            ButtonKind::Disabled
        } else {
            ButtonKind::Primary
        };
        button("new-terminal", label, kind, cx)
            .debug_selector(|| "new-terminal".to_string())
            .on_click(cx.listener(move |tab, _, _, cx| tab.open(folder.clone(), cx)))
    }

    fn other_folders(&self, cx: &Context<TerminalTab>) -> impl IntoElement {
        let label = format!("{} {CHEVRON}", labels::ANOTHER_FOLDER);
        button("another-folder", label, ButtonKind::Secondary, cx)
            .debug_selector(|| "another-folder".to_string())
            .relative()
            .on_click(
                cx.listener(|tab, _, window, cx| tab.open_menu(MenuKind::OtherFolders, window, cx)),
            )
            .child(self.remember_place(MenuKind::OtherFolders))
    }

    fn body(&self, cx: &Context<TerminalTab>) -> AnyElement {
        if let Some(failed) = self.picked_failed_start(cx) {
            return self.failed_start(failed, cx);
        }
        let Some(attachment) = &self.attachment else {
            return div().flex_1().into_any_element();
        };
        div()
            .flex_1()
            .min_h_0()
            .child(attachment.view.clone())
            .into_any_element()
    }
}

fn shell_that_cant_start(error: &CallError) -> Option<CantStartShellData> {
    let CallError::Rpc(error) = error else {
        return None;
    };
    (error.code == code::CANT_START_SHELL)
        .then(|| error.data_as())
        .flatten()
}

fn next_to(items: &[ItemKey], item: &ItemKey) -> Option<ItemKey> {
    let place = items.iter().position(|known| known == item)?;
    let before = place.checked_sub(1);
    before
        .and_then(|before| items.get(before))
        .or_else(|| items.get(place + 1))
        .cloned()
}

fn close_label() -> SharedString {
    labels::CLOSE.into()
}

impl Render for TerminalTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<TerminalTab>) -> impl IntoElement {
        if let Some(focus) = self.wants_focus.take() {
            focus.focus(window, cx);
        }
        let has_items = !self.items(cx).is_empty();
        let tab = div()
            .debug_selector(|| "terminal-tab".to_string())
            .on_action(cx.listener(TerminalTab::on_clear))
            .flex()
            .flex_col()
            .size_full();
        let tab = if has_items {
            tab.child(self.row(cx)).child(self.body(cx))
        } else {
            tab.child(self.no_terminal(cx))
        };
        tab.children(self.band(cx))
            .children(self.menu(window, cx).into_iter().flatten())
            .children(self.question(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(numbers: &[u32]) -> Vec<ItemKey> {
        numbers
            .iter()
            .map(|number| ItemKey::FailedStart(*number))
            .collect()
    }

    #[test]
    fn closing_a_terminal_picks_the_one_before_it() {
        let items = items(&[1, 2, 3]);
        assert_eq!(next_to(&items, &items[2]), Some(items[1].clone()));
        assert_eq!(next_to(&items, &items[0]), Some(items[1].clone()));
        assert_eq!(next_to(&items[..1], &items[0]), None);
    }
}
