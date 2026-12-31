mod disk;
mod links;
pub mod marks;
pub mod reading;
mod saving;
mod view;

use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use futures::lock::Mutex;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, EventEmitter, FocusHandle,
    Focusable, Pixels, ScrollHandle, Subscription, Task, Window,
};
use gpui_component::Rope;
use gpui_component::input::{EditorState, InputEvent};
use tako_protocol::note::{Note, NoteId, NoteLinks, split_frontmatter};
use tako_protocol::storage::RepoId;

use self::links::LinkMenu;
use self::marks::Mark;
pub use self::view::KEY_CONTEXT;
use crate::connection::{Connection, ConnectionEvent};
use crate::editor::compare::Compare;
use crate::editor::disk_look::Stamp;
use crate::editor::file_store::{self, CantOpen, DiskFile, WhyNot};
use crate::editor::folders::SessionFolders;
use crate::labels::notes as labels;
use crate::link_state::LinkState;

const MARKDOWN: &str = "markdown";

pub enum NoteEvent {
    Made,
    Closed,
}

impl EventEmitter<NoteEvent> for OpenNote {}

pub struct OpenNote {
    connection: Entity<Connection>,
    window: AnyWindowHandle,
    row: Option<Note>,
    links_of_a_new_note: NoteLinks,
    read: Read,
    turn: Arc<Mutex<()>>,
    cant_change: Option<String>,
    link_menu: Option<LinkMenu>,
    text_place: Rc<Cell<Bounds<Pixels>>>,
    pressed_a_link: Arc<AtomicBool>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    saver: Task<()>,
    watching: Task<()>,
    _subscriptions: [Subscription; 2],
}

enum Read {
    NotYet,
    CantOpen(Box<CantOpen>),
    Text(Box<NoteText>),
}

struct NoteText {
    file: Option<NoteOnDisk>,
    state: Entity<EditorState>,
    is_the_whole_file: bool,
    is_writing: bool,
    saved: Rope,
    unsaved_since: Option<Instant>,
    save: SaveState,
    conflict: Option<Conflict>,
    compare: Option<Compare>,
    _changes: [Subscription; 2],
}

struct NoteOnDisk {
    disk: DiskFile,
    head: String,
    folders: SessionFolders,
    looked_at: Option<Stamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SaveState {
    Saved,
    Saving,
    WaitsForTakod,
    Failed(String),
}

enum Conflict {
    Changed {
        disk: Box<DiskFile>,
        text: HeadAndBody,
    },
    NotText,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HeadAndBody {
    head: String,
    body: String,
}

impl HeadAndBody {
    fn of(text: &str, is_the_whole_file: bool) -> HeadAndBody {
        let split = split_frontmatter(text).ok();
        let with_fields = split.filter(|split| split.yaml.is_some() && !is_the_whole_file);
        let body = with_fields.map_or(text, |split| split.body.trim_start_matches('\n'));
        HeadAndBody {
            head: text[..text.len() - body.len()].to_string(),
            body: body.to_string(),
        }
    }
}

impl NoteText {
    fn new(
        body: &str,
        file: Option<NoteOnDisk>,
        is_the_whole_file: bool,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) -> NoteText {
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(MARKDOWN)
                .line_number(false)
                .soft_wrap(true)
                .folding(false)
                .indent_guides(false)
                .match_brackets(false)
                .placeholder(labels::WRITE_ANYTHING)
                .default_value(body.to_string())
        });
        let changes = [
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &state,
                window,
                |note, state, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => note.typed(cx),
                    InputEvent::Blur => {
                        let is_back = state.focus_handle(cx).is_focused(window);
                        note.save(cx).detach();
                        if window.is_window_active() && !is_back && note.link_menu.is_none() {
                            note.stop_writing(cx);
                        }
                    }
                    InputEvent::Focus | InputEvent::PressEnter { .. } => {}
                },
            ),
        ];
        NoteText {
            saved: state.read(cx).text().clone(),
            file,
            state,
            is_the_whole_file,
            is_writing: false,
            unsaved_since: None,
            save: SaveState::Saved,
            conflict: None,
            compare: None,
            _changes: changes,
        }
    }

    fn now(&self, cx: &App) -> Rope {
        self.state.read(cx).text().clone()
    }

    fn has_your_text(&self, cx: &App) -> bool {
        self.now(cx) != self.saved
    }

    fn is_unsaved(&self, cx: &App) -> bool {
        self.has_your_text(cx) || self.conflict.is_some()
    }
}

fn doesnt_open(row: &Note) -> CantOpen {
    let is_too_big = row
        .error
        .as_ref()
        .is_some_and(|error| error.message == Note::TOO_BIG);
    let reason = if is_too_big {
        WhyNot::TooBig
    } else {
        WhyNot::OtherEncoding
    };
    CantOpen {
        path: row.path.clone(),
        place: None,
        size: fs::metadata(&row.path).ok().map(|found| found.len()),
        reason,
    }
}

impl OpenNote {
    pub fn open(
        row: Note,
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) -> OpenNote {
        let mut note = OpenNote::with(connection, window, cx);
        note.row = Some(row);
        note.read_the_file(cx);
        note
    }

    pub fn new_one(
        repo: Option<RepoId>,
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) -> OpenNote {
        let mut note = OpenNote::with(connection, window, cx);
        note.links_of_a_new_note.repo = repo;
        let mut text = NoteText::new("", None, false, window, cx);
        text.is_writing = true;
        text.state.update(cx, |state, cx| state.focus(window, cx));
        note.read = Read::Text(Box::new(text));
        note
    }

    fn with(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) -> OpenNote {
        let subscriptions = [
            cx.observe(&connection, |note, connection, cx| {
                let is_back = connection.read(cx).state() == LinkState::Connected;
                let waits = note.text().map(|text| &text.save) == Some(&SaveState::WaitsForTakod);
                if is_back && waits {
                    note.save(cx).detach();
                }
            }),
            cx.subscribe(&connection, |note, _, event, cx| {
                if matches!(event, ConnectionEvent::NotesChanged) {
                    note.read_the_row(cx);
                }
            }),
        ];
        OpenNote {
            connection,
            window: window.window_handle(),
            row: None,
            links_of_a_new_note: NoteLinks::default(),
            read: Read::NotYet,
            turn: Arc::default(),
            cant_change: None,
            link_menu: None,
            text_place: Rc::default(),
            pressed_a_link: Arc::default(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            saver: Task::ready(()),
            watching: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn id(&self) -> Option<&NoteId> {
        self.row.as_ref().map(|row| &row.note)
    }

    #[cfg(test)]
    pub fn text_now(&self, cx: &App) -> String {
        let text = self.text().map(|text| text.now(cx).to_string());
        text.unwrap_or_default()
    }

    pub fn is_unsaved(&self, cx: &App) -> bool {
        self.text().is_some_and(|text| text.is_unsaved(cx))
    }

    pub fn is_empty(&self, cx: &App) -> bool {
        let text = self.text();
        self.row.is_none() && text.is_some_and(|text| text.now(cx).to_string().trim().is_empty())
    }

    fn text(&self) -> Option<&NoteText> {
        match &self.read {
            Read::Text(text) => Some(text),
            Read::NotYet | Read::CantOpen(_) => None,
        }
    }

    fn text_mut(&mut self) -> Option<&mut NoteText> {
        match &mut self.read {
            Read::Text(text) => Some(text),
            Read::NotYet | Read::CantOpen(_) => None,
        }
    }

    fn links(&self) -> NoteLinks {
        self.row
            .as_ref()
            .map_or_else(|| self.links_of_a_new_note.clone(), links_of)
    }

    fn read_the_file(&mut self, cx: &mut Context<OpenNote>) {
        let Some(row) = self.row.clone() else {
            return;
        };
        let window = self.window;
        let opening = cx.background_spawn(async move {
            let folders = SessionFolders::only(notes_folder(&row));
            let opened = if row.opens() {
                file_store::open(&row.path, &folders)
            } else {
                Err(Box::new(doesnt_open(&row)))
            };
            (row.error.is_some(), folders, opened)
        });
        cx.spawn(async move |note, cx| {
            let (has_broken_fields, folders, opened) = opening.await;
            window
                .update(cx, |_, window, cx| {
                    note.update(cx, |note, cx| {
                        note.opened(opened, has_broken_fields, folders, window, cx);
                    })
                    .ok()
                })
                .ok();
        })
        .detach();
    }

    fn opened(
        &mut self,
        opened: Result<(DiskFile, String), Box<CantOpen>>,
        has_broken_fields: bool,
        folders: SessionFolders,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) {
        self.read = match opened {
            Err(cant_open) => Read::CantOpen(cant_open),
            Ok((disk, text)) => {
                let HeadAndBody { head, body } = HeadAndBody::of(&text, has_broken_fields);
                let file = NoteOnDisk {
                    disk,
                    head,
                    folders,
                    looked_at: None,
                };
                let text = NoteText::new(&body, Some(file), has_broken_fields, window, cx);
                Read::Text(Box::new(text))
            }
        };
        cx.notify();
    }

    fn read_the_row(&mut self, cx: &mut Context<OpenNote>) {
        let Some(note) = self.id().cloned() else {
            return;
        };
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.get_note(note, cx));
        cx.spawn(async move |note, cx| {
            if let Ok(row) = reading.await {
                note.update(cx, |note, cx| note.row_changed(row, cx)).ok();
            }
        })
        .detach();
    }

    fn row_changed(&mut self, row: Note, cx: &mut Context<OpenNote>) {
        let is_broken = row.error.is_some();
        self.row = Some(row);
        let splits_another_way = self
            .text()
            .is_none_or(|text| text.is_the_whole_file != is_broken && !text.is_writing);
        if splits_another_way && !self.is_unsaved(cx) {
            self.read_the_file(cx);
        }
        cx.notify();
    }

    fn can_write(&self) -> bool {
        let file = self.text().and_then(|text| text.file.as_ref());
        file.is_none_or(|file| file.disk.place.is_some())
    }

    fn start_writing(&mut self, caret: usize, window: &mut Window, cx: &mut Context<OpenNote>) {
        if !self.can_write() {
            return;
        }
        let Some(text) = self.text_mut() else {
            return;
        };
        text.is_writing = true;
        text.state.update(cx, |state, cx| {
            state.set_selections(vec![(caret..caret, false)], cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    fn stop_writing(&mut self, cx: &mut Context<OpenNote>) {
        let is_a_new_note = self.row.is_none();
        if let Some(text) = self.text_mut().filter(|text| text.is_writing) {
            text.is_writing = is_a_new_note && text.now(cx).to_string().trim().is_empty();
            self.save(cx).detach();
            cx.notify();
        }
    }

    pub fn leave(&mut self, cx: &mut Context<OpenNote>) {
        self.link_menu = None;
        self.cant_change = None;
        self.watching = Task::ready(());
        self.stop_writing(cx);
    }

    pub fn stop_watching(&mut self) {
        self.watching = Task::ready(());
    }

    pub fn write_at_the_end(&mut self, window: &mut Window, cx: &mut Context<OpenNote>) {
        let end = self.text().map(|text| text.now(cx).len());
        self.start_writing(end.unwrap_or_default(), window, cx);
    }

    pub fn press(&mut self, mark: Mark, window: &mut Window, cx: &mut Context<OpenNote>) {
        let Some(text) = self.text().filter(|text| !text.is_the_whole_file) else {
            return;
        };
        if !text.is_writing {
            self.write_at_the_end(window, cx);
        }
        let Some(text) = self.text().filter(|text| text.is_writing) else {
            return;
        };
        text.state.update(cx, |state, cx| {
            let change = mark.change(&state.text().to_string(), &state.selected_range());
            state.set_selected_range(change.old, cx);
            state.replace(change.new, window, cx);
            state.set_selected_range(change.selected, cx);
            state.focus(window, cx);
        });
    }

    fn go_on_writing_when_the_focus_is_back(&mut self, window: &Window, cx: &App) {
        let can_write = self.can_write();
        if let Some(text) = self.text_mut().filter(|_| can_write)
            && text.state.focus_handle(cx).is_focused(window)
        {
            text.is_writing = true;
        }
    }

    pub fn named(&self, cx: &App) -> String {
        if let Some(row) = &self.row {
            return labels::shown_path(&row.path);
        }
        let text = self.text().map(|text| text.now(cx).to_string());
        let text = text.unwrap_or_default();
        text.trim().lines().next().unwrap_or_default().to_string()
    }

    fn close(&mut self, cx: &mut Context<OpenNote>) {
        self.read = Read::NotYet;
        cx.emit(NoteEvent::Closed);
    }
}

fn links_of(row: &Note) -> NoteLinks {
    NoteLinks {
        repo: row.repo.clone(),
        code: row.code.clone(),
        concepts: row.concepts.clone(),
    }
}

fn notes_folder(row: &Note) -> &Path {
    let depth = row.note.0.split('/').count();
    row.path.ancestors().nth(depth).unwrap_or(&row.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_text_starts_after_the_fields_and_the_empty_lines() {
        let text = "---\nby: you\n---\n\n# Keys\n\nMore.\n";
        let split = HeadAndBody::of(text, false);
        assert_eq!(split.head, "---\nby: you\n---\n\n");
        assert_eq!(split.body, "# Keys\n\nMore.\n");
    }

    #[test]
    fn a_note_with_no_fields_or_broken_ones_is_all_yours() {
        for (text, is_the_whole_file) in [
            ("# Keys\n", false),
            ("\n# Keys\n", false),
            ("---\nby: you\n", false),
            ("---\nby: [\n---\n# Keys\n", true),
        ] {
            let split = HeadAndBody::of(text, is_the_whole_file);
            assert_eq!((split.head.as_str(), split.body.as_str()), ("", text));
        }
    }
}
