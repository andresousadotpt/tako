mod filters;
mod list;
pub mod note;
mod nothing;
mod pick_menu;
mod row_menu;
mod view;

use std::collections::HashMap;
use std::fs;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Subscription, Task, Window,
};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::CallError;
use tako_protocol::ask::ErrorSource;
use tako_protocol::index::{IndexProgress, RootKind, RootState};
use tako_protocol::learner::Area;
use tako_protocol::note::{
    Note, NoteAbout, NoteId, NoteListFiltersResult, NoteListParams, NoteListResult, WrittenBy,
};
use tako_protocol::storage::RepoId;

use self::filters::FilterMenu;
use self::list::{Deleted, Rows};
use self::note::{NoteEvent, OpenNote};
use self::row_menu::RowMenu;
use crate::connection::{Connection, ConnectionEvent};
use crate::labels::notes as labels;
use crate::link_state::LinkState;
use crate::session_view::{AskAnAgent, is_narrow};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Filters {
    by: Option<WrittenBy>,
    about: Option<NoteAbout>,
    area: Option<Area>,
}

pub struct NotesPage {
    connection: Entity<Connection>,
    search: Entity<InputState>,
    counted: Option<usize>,
    filters: Filters,
    to_filter: NoteListFiltersResult,
    listed: Option<NoteListResult>,
    sizes: HashMap<NoteId, u64>,
    deleted: Vec<Deleted>,
    rows: Rows,
    list_focus: FocusHandle,
    cant_list: Option<String>,
    cant_change: Option<String>,
    ask_error: Option<(ErrorSource, String)>,
    is_indexing: bool,
    is_open: bool,
    shows_the_note: bool,
    note: Option<Entity<OpenNote>>,
    left_unsaved: Vec<Entity<OpenNote>>,
    menu: Option<FilterMenu>,
    row_menu: Option<RowMenu>,
    asked: Option<u64>,
    reading: Task<()>,
    reading_filters: Task<()>,
    reading_the_index: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<AskAnAgent> for NotesPage {}

impl NotesPage {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<NotesPage>,
    ) -> NotesPage {
        let search = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.observe(&connection, |page, _, cx| page.read(cx)),
            cx.subscribe(&connection, |page, _, event, cx| match event {
                ConnectionEvent::NotesChanged => page.read_again(cx),
                ConnectionEvent::IndexProgress(progress) => page.index_moved(progress, cx),
                _ => {}
            }),
            cx.subscribe(&search, |page, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    page.look_again(cx);
                }
            }),
        ];
        NotesPage {
            connection,
            search,
            counted: None,
            filters: Filters::default(),
            to_filter: NoteListFiltersResult::default(),
            listed: None,
            sizes: HashMap::new(),
            deleted: Vec::new(),
            rows: Rows::default(),
            list_focus: cx.focus_handle(),
            cant_list: None,
            cant_change: None,
            ask_error: None,
            is_indexing: false,
            is_open: false,
            shows_the_note: false,
            note: None,
            left_unsaved: Vec::new(),
            menu: None,
            row_menu: None,
            asked: None,
            reading: Task::ready(()),
            reading_filters: Task::ready(()),
            reading_the_index: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<NotesPage>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.asked = None;
        if let Some(note) = &self.note {
            note.update(cx, |note, cx| note.watch(cx));
        }
        self.read(cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<NotesPage>) {
        if !self.is_open {
            return;
        }
        self.is_open = false;
        self.shows_the_note = false;
        self.menu = None;
        self.row_menu = None;
        self.cant_change = None;
        self.ask_error = None;
        self.deleted.clear();
        self.leave_the_note(cx);
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<NotesPage>,
    ) {
        self.ask_error = error;
        cx.notify();
    }

    #[cfg(test)]
    pub fn note(&self) -> Option<&Entity<OpenNote>> {
        self.note.as_ref()
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    fn wanted(&self, cx: &App) -> NoteListParams {
        NoteListParams {
            query: self.query(cx),
            by: self.filters.by,
            about: self.filters.about.clone(),
            area: self.filters.area.clone(),
            offset: 0,
            limit: None,
        }
    }

    fn read(&mut self, cx: &mut Context<NotesPage>) {
        let connection = self.connection.read(cx);
        if !self.is_open || connection.state() != LinkState::Connected {
            return;
        }
        let generation = connection.generation();
        if self.asked != Some(generation) {
            self.asked = Some(generation);
            self.read_the_index(cx);
            self.read_again(cx);
        }
    }

    fn read_again(&mut self, cx: &mut Context<NotesPage>) {
        if self.is_open {
            let shown = self.listed.as_ref().map_or(0, |listed| listed.notes.len());
            self.read_the_list(shown, cx);
            self.read_the_filters(cx);
        }
    }

    fn look_again(&mut self, cx: &mut Context<NotesPage>) {
        self.rows.start_at_the_top();
        self.read_the_list(0, cx);
        cx.notify();
    }

    fn read_the_list(&mut self, at_least: usize, cx: &mut Context<NotesPage>) {
        let params = self.wanted(cx);
        let reading = self.connection.update(cx, |connection, cx| {
            connection.list_notes(params, at_least, cx)
        });
        self.reading = cx.spawn(async move |page, cx| {
            let listed = reading.await;
            let sizes = match &listed {
                Ok(listed) => sizes_of_the_big_ones(&listed.notes),
                Err(_) => HashMap::new(),
            };
            page.update(cx, |page, cx| page.show(listed, sizes, cx))
                .ok();
        });
    }

    fn show(
        &mut self,
        listed: Result<NoteListResult, CallError>,
        sizes: HashMap<NoteId, u64>,
        cx: &mut Context<NotesPage>,
    ) {
        match listed {
            Ok(listed) => {
                self.cant_list = None;
                self.sizes = sizes;
                self.listed = Some(listed);
                self.show_the_rows();
            }
            Err(CallError::Closed) => self.asked = None,
            Err(error) => self.cant_list = Some(labels::without_its_code(&error.to_string())),
        }
        cx.notify();
    }

    fn show_the_rows(&mut self) {
        let notes = self.listed.as_ref().map(|listed| listed.notes.as_slice());
        self.rows.show(notes.unwrap_or_default(), &self.deleted);
    }

    fn read_more(&mut self, cx: &mut Context<NotesPage>) {
        let Some(listed) = &self.listed else {
            return;
        };
        let has_more = listed.notes.len() < listed.matches as usize;
        if has_more && self.rows.asks_for_more(listed.notes.len()) {
            self.read_the_list(listed.notes.len() + 1, cx);
        }
    }

    fn read_the_filters(&mut self, cx: &mut Context<NotesPage>) {
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.list_note_filters(cx));
        self.reading_filters = cx.spawn(async move |page, cx| {
            if let Ok(filters) = reading.await {
                page.update(cx, |page, cx| {
                    page.to_filter = filters;
                    cx.notify();
                })
                .ok();
            }
        });
    }

    fn read_the_index(&mut self, cx: &mut Context<NotesPage>) {
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.index_status(cx));
        self.reading_the_index = cx.spawn(async move |page, cx| {
            let Ok(status) = reading.await else {
                return;
            };
            let mut roots = status.roots.iter();
            let own = roots.find(|root| root.kind == RootKind::Tako);
            let is_indexing = own.is_some_and(|root| root.state == RootState::Indexing);
            page.update(cx, |page, cx| {
                page.is_indexing = status.rebuilding || is_indexing;
                cx.notify();
            })
            .ok();
        });
    }

    fn index_moved(&mut self, progress: &IndexProgress, cx: &mut Context<NotesPage>) {
        let can_be_over = self.is_indexing && progress.state != RootState::Indexing;
        if self.is_open && (can_be_over || !self.is_indexing) {
            self.read_the_index(cx);
        }
    }

    fn count_the_notes(&mut self, window: &mut Window, cx: &mut Context<NotesPage>) {
        let total = self.listed.as_ref().map(|listed| listed.total as usize);
        if self.counted == total {
            return;
        }
        self.counted = total;
        let text = labels::search(total.unwrap_or_default());
        self.search
            .update(cx, |search, cx| search.set_placeholder(text, window, cx));
    }

    fn show_the_first_note(&mut self, window: &mut Window, cx: &mut Context<NotesPage>) {
        if self.note.is_some() || !self.is_open || is_narrow(window) {
            return;
        }
        let first = self.listed.as_ref().and_then(|listed| listed.notes.first());
        if let Some(first) = first.cloned() {
            self.open_a_row(first, window, cx);
        }
    }

    fn pick(&mut self, row: Note, window: &mut Window, cx: &mut Context<NotesPage>) {
        self.shows_the_note = true;
        self.open_a_row(row, window, cx);
        cx.notify();
    }

    fn open_a_row(&mut self, row: Note, window: &mut Window, cx: &mut Context<NotesPage>) {
        if self.shown_note(cx).as_ref() == Some(&row.note) {
            return;
        }
        self.leave_the_note(cx);
        let mut left = self.left_unsaved.iter();
        let place = left.position(|note| note.read(cx).id() == Some(&row.note));
        let note = match place {
            Some(place) => self.left_unsaved.remove(place),
            None => {
                let connection = self.connection.clone();
                cx.new(|cx| OpenNote::open(row, connection, window, cx))
            }
        };
        self.show_the_note(note, window, cx);
    }

    pub fn new_note(
        &mut self,
        repo: Option<RepoId>,
        window: &mut Window,
        cx: &mut Context<NotesPage>,
    ) {
        self.leave_the_note(cx);
        let connection = self.connection.clone();
        let note = cx.new(|cx| OpenNote::new_one(repo, connection, window, cx));
        self.shows_the_note = true;
        self.show_the_note(note, window, cx);
    }

    pub fn open_the_note(
        &mut self,
        note: NoteId,
        window: &mut Window,
        cx: &mut Context<NotesPage>,
    ) {
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.get_note(note, cx));
        cx.spawn_in(window, async move |page, cx| {
            let read = reading.await;
            page.update_in(cx, |page, window, cx| match read {
                Ok(row) => page.pick(row, window, cx),
                Err(error) => {
                    page.cant_change = Some(labels::cant_open(&error.to_string()));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_the_note(
        &mut self,
        note: Entity<OpenNote>,
        window: &mut Window,
        cx: &mut Context<NotesPage>,
    ) {
        note.update(cx, |note, cx| note.watch(cx));
        cx.observe(&note, |page, _, cx| {
            page.forget_the_saved_ones(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&note, window, |page, note, event, _, cx| match event {
            NoteEvent::Made => page.read_again(cx),
            NoteEvent::Closed => page.note_closed(&note.clone(), cx),
        })
        .detach();
        self.note = Some(note);
        cx.notify();
    }

    fn note_closed(&mut self, closed: &Entity<OpenNote>, cx: &mut Context<NotesPage>) {
        self.left_unsaved.retain(|note| note != closed);
        let id = closed.read(cx).id().cloned();
        if let Some(listed) = &mut self.listed {
            listed.notes.retain(|note| Some(&note.note) != id.as_ref());
        }
        self.show_the_rows();
        if self.note.as_ref() == Some(closed) {
            self.note = None;
            self.shows_the_note = false;
        }
        self.read_again(cx);
        cx.notify();
    }

    fn leave_the_note(&mut self, cx: &mut Context<NotesPage>) {
        let Some(note) = self.note.clone() else {
            return;
        };
        note.update(cx, |note, cx| note.leave(cx));
        let (is_unsaved, is_empty) = {
            let note = note.read(cx);
            (note.is_unsaved(cx), note.is_empty(cx))
        };
        if self.is_open || is_empty {
            self.note = None;
        }
        if is_unsaved && !is_empty && !self.left_unsaved.contains(&note) {
            self.left_unsaved.push(note);
        }
    }

    fn forget_the_saved_ones(&mut self, cx: &mut Context<NotesPage>) {
        self.left_unsaved
            .retain(|note| note.read(cx).is_unsaved(cx));
    }

    fn back_to_all_notes(&mut self, cx: &mut Context<NotesPage>) {
        self.shows_the_note = false;
        let is_empty = self
            .note
            .as_ref()
            .is_some_and(|note| note.read(cx).is_empty(cx));
        if is_empty {
            self.leave_the_note(cx);
        } else if let Some(note) = &self.note {
            note.update(cx, |note, cx| {
                note.leave(cx);
                note.watch(cx);
            });
        }
        cx.notify();
    }

    fn shown_note(&self, cx: &App) -> Option<NoteId> {
        self.note.as_ref()?.read(cx).id().cloned()
    }

    fn unsaved_notes(&self, cx: &App) -> Vec<Entity<OpenNote>> {
        let mut notes = self.left_unsaved.clone();
        notes.extend(
            self.note
                .iter()
                .filter(|note| !notes.contains(note))
                .cloned()
                .collect::<Vec<_>>(),
        );
        notes.retain(|note| note.read(cx).is_unsaved(cx) && !note.read(cx).is_empty(cx));
        notes
    }

    pub fn has_unsaved_text(&self, cx: &App) -> bool {
        !self.unsaved_notes(cx).is_empty()
    }

    pub fn unsaved_paths(&self, cx: &App) -> Vec<String> {
        let notes = self.unsaved_notes(cx);
        notes.iter().map(|note| note.read(cx).named(cx)).collect()
    }

    pub fn save_all(&self, cx: &mut Context<NotesPage>) -> Task<()> {
        let saves: Vec<Task<()>> = self
            .unsaved_notes(cx)
            .into_iter()
            .map(|note| note.update(cx, |note, cx| note.save(cx)))
            .collect();
        cx.spawn(async move |_, _| {
            for save in saves {
                save.await;
            }
        })
    }

    pub fn discard_all(&mut self, cx: &mut Context<NotesPage>) {
        self.left_unsaved.clear();
        if self.has_unsaved_text(cx) {
            self.note = None;
        }
    }

    pub fn show_an_unsaved_note(&mut self, window: &mut Window, cx: &mut Context<NotesPage>) {
        let first = self.unsaved_notes(cx).into_iter().next();
        let Some(first) = first.filter(|first| self.note.as_ref() != Some(first)) else {
            self.shows_the_note = true;
            return;
        };
        self.leave_the_note(cx);
        self.left_unsaved.retain(|note| *note != first);
        self.shows_the_note = true;
        self.show_the_note(first, window, cx);
    }
}

fn sizes_of_the_big_ones(notes: &[Note]) -> HashMap<NoteId, u64> {
    let is_too_big = |note: &&Note| {
        let error = note.error.as_ref();
        error.is_some_and(|error| error.message == Note::TOO_BIG)
    };
    notes
        .iter()
        .filter(is_too_big)
        .filter_map(|note| Some((note.note.clone(), fs::metadata(&note.path).ok()?.len())))
        .collect()
}
