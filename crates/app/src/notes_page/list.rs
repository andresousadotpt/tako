use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, ListAlignment,
    ListOffset, ListState, MouseButton, MouseDownEvent, ParentElement, Pixels, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window, div, list, px,
};
use gpui_component::scroll::Scrollbar;
use tako_protocol::CallError;
use tako_protocol::note::{DeletedNote, Note, NoteId, WrittenBy};

use super::NotesPage;
use crate::labels::notes as labels;
use crate::labels::undo::UNDO;
use crate::parts::button::{ButtonKind, button};
use crate::parts::repo_badge::{badge_code, name_of_repo};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROWS_AROUND_THE_VIEW: Pixels = px(300.);
const ROWS_LEFT_WHEN_MORE_LOAD: usize = 20;
const SIDE: f32 = 12.;
const DOT: &str = " · ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Deleted {
    title: String,
    what: DeletedNote,
    place: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Row {
    Note(Box<Note>),
    Deleted(Deleted),
}

pub(super) struct Rows {
    shown: Vec<Row>,
    state: ListState,
    asked_with: usize,
}

impl Default for Rows {
    fn default() -> Rows {
        Rows {
            shown: Vec::new(),
            state: ListState::new(0, ListAlignment::Top, ROWS_AROUND_THE_VIEW),
            asked_with: 0,
        }
    }
}

impl Rows {
    pub fn show(&mut self, notes: &[Note], deleted: &[Deleted]) {
        let shown = with_the_deleted(notes, deleted);
        self.asked_with = 0;
        if self.shown == shown {
            return;
        }
        let same_at_the_top = self
            .shown
            .iter()
            .zip(&shown)
            .take_while(|(old, new)| old == new)
            .count();
        self.state.splice(
            same_at_the_top..self.shown.len(),
            shown.len() - same_at_the_top,
        );
        self.shown = shown;
    }

    pub fn start_at_the_top(&self) {
        self.state.scroll_to(ListOffset::default());
    }

    pub fn asks_for_more(&mut self, notes: usize) -> bool {
        let is_new = self.asked_with != notes;
        self.asked_with = notes;
        is_new
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    fn place_of(&self, note: &NoteId) -> Option<usize> {
        let is_it = |row: &Row| matches!(row, Row::Note(own) if own.note == *note);
        self.shown.iter().position(is_it)
    }

    fn note_near(&self, place: usize, step: isize) -> Option<&Note> {
        let mut places = std::iter::successors(place.checked_add_signed(step), |place| {
            place.checked_add_signed(step)
        })
        .take_while(|place| *place < self.shown.len());
        places.find_map(|place| match &self.shown[place] {
            Row::Note(note) => Some(note.as_ref()),
            Row::Deleted(_) => None,
        })
    }
}

fn with_the_deleted(notes: &[Note], deleted: &[Deleted]) -> Vec<Row> {
    let mut rows: Vec<Row> = notes
        .iter()
        .map(|note| Row::Note(Box::new(note.clone())))
        .collect();
    let mut deleted: Vec<&Deleted> = deleted.iter().collect();
    deleted.sort_by_key(|deleted| deleted.place);
    for own in deleted {
        rows.insert(own.place.min(rows.len()), Row::Deleted(own.clone()));
    }
    rows
}

impl NotesPage {
    pub(super) fn rows(&self, cx: &Context<NotesPage>) -> Stateful<Div> {
        let rows = list(
            self.rows.state.clone(),
            cx.processor(|page, place, _, cx| page.row(place, cx)),
        )
        .size_full();
        let keys = cx.listener(|page, event: &KeyDownEvent, window, cx| {
            if page.list_key(&event.keystroke, window, cx) {
                cx.stop_propagation();
            }
        });
        div()
            .id("note-rows")
            .debug_selector(|| "note-rows".to_string())
            .role(Role::ListBox)
            .track_focus(&self.list_focus)
            .on_key_down(keys)
            .relative()
            .flex_1()
            .min_h_0()
            .child(rows)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.rows.state)),
            )
    }

    fn list_key(
        &mut self,
        pressed: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<NotesPage>,
    ) -> bool {
        if pressed.modifiers.modified() {
            return false;
        }
        match pressed.key.as_str() {
            "down" => self.pick_near(1, window, cx),
            "up" => self.pick_near(-1, window, cx),
            "backspace" | "delete" => {
                if let Some(note) = self.shown_note(cx) {
                    self.delete(note, cx);
                }
            }
            "enter" => {
                self.shows_the_note = true;
                if let Some(note) = self.note.clone() {
                    note.update(cx, |note, cx| note.write_at_the_end(window, cx));
                }
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    fn pick_near(&mut self, step: isize, window: &mut Window, cx: &mut Context<NotesPage>) {
        let now = self.shown_note(cx);
        let place = now.and_then(|note| self.rows.place_of(&note));
        let next = match place {
            Some(place) => self.rows.note_near(place, step).cloned(),
            None => None,
        };
        if let Some(next) = next {
            if let Some(place) = self.rows.place_of(&next.note) {
                self.rows.state.scroll_to_reveal_item(place);
            }
            self.open_a_row(next, window, cx);
        }
    }

    fn row(&mut self, place: usize, cx: &mut Context<NotesPage>) -> AnyElement {
        if place + ROWS_LEFT_WHEN_MORE_LOAD >= self.rows.shown.len() {
            self.read_more(cx);
        }
        match self.rows.shown.get(place) {
            Some(Row::Note(note)) => self.note_row(note, cx),
            Some(Row::Deleted(deleted)) => deleted_row(deleted, cx),
            None => div().into_any_element(),
        }
    }

    fn note_row(&self, note: &Note, cx: &Context<NotesPage>) -> AnyElement {
        let palette = cx.palette();
        let is_shown = self.shown_note(cx).as_ref() == Some(&note.note);
        let selector = format!("note-{}", note.note.0);
        let hover = hsla(palette.subtle);
        let title = title_of(note);
        let (words, color) = match &note.error {
            Some(error) => {
                let size = self.sizes.get(&note.note).copied();
                (labels::why_it_has_no_words(error, size), palette.soon)
            }
            None => (note.first_words.clone(), palette.text_soft),
        };
        let (pressed, pointed) = (note.clone(), note.clone());
        let open_menu = move |page: &mut NotesPage,
                              event: &MouseDownEvent,
                              window: &mut Window,
                              cx: &mut Context<NotesPage>| {
            page.open_the_row_menu(pointed.clone(), event.position, window, cx);
        };
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_label(title.clone())
            .aria_selected(is_shown)
            .flex()
            .flex_col()
            .w_full()
            .gap(px(3.))
            .px(px(SIDE))
            .py(px(11.))
            .border_b_1()
            .border_color(hsla(palette.border))
            .cursor_pointer()
            .when(is_shown, |row| row.bg(hsla(palette.ice)))
            .when(!is_shown, |row| row.hover(move |style| style.bg(hover)))
            .on_click(cx.listener(move |page, _, window, cx| {
                page.list_focus.focus(window, cx);
                page.pick(pressed.clone(), window, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(open_menu))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_role(TextRole::Label, cx)
                            .text_color(hsla(palette.text))
                            .child(title),
                    )
                    .children(tag_of(note, cx)),
            )
            .when(!words.is_empty(), |row| {
                row.child(
                    div()
                        .line_clamp(2)
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(color))
                        .child(words),
                )
            })
            .child(
                div()
                    .truncate()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(bottom_line(note, cx)),
            )
            .into_any_element()
    }

    pub(super) fn delete(&mut self, note: NoteId, cx: &mut Context<NotesPage>) {
        self.cant_change = None;
        let Some(place) = self.rows.place_of(&note) else {
            return;
        };
        let Some(Row::Note(row)) = self.rows.shown.get(place) else {
            return;
        };
        let title = title_of(row);
        let open = self.note.clone();
        let open = open.filter(|open| open.read(cx).id() == Some(&note));
        let saving = open.as_ref().map(|open| {
            open.update(cx, |open, cx| {
                open.stop_watching();
                open.save(cx)
            })
        });
        let connection = self.connection.clone();
        cx.spawn(async move |page, cx| {
            if let Some(saving) = saving {
                saving.await;
            }
            let deleting = connection.update(cx, |connection, cx| {
                connection.delete_note(note.clone(), cx)
            });
            let deleted = deleting.await;
            page.update(cx, |page, cx| match deleted {
                Ok(what) => {
                    let deleted = Deleted { title, what, place };
                    page.is_deleted(&note, deleted, open.as_ref(), cx);
                }
                Err(error) => {
                    if let Some(open) = open {
                        open.update(cx, |open, cx| open.watch(cx));
                    }
                    page.change_failed(&error, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn is_deleted(
        &mut self,
        note: &NoteId,
        deleted: Deleted,
        open: Option<&gpui::Entity<super::OpenNote>>,
        cx: &mut Context<NotesPage>,
    ) {
        if open.is_some() && self.note.as_ref() == open {
            self.note = None;
            self.shows_the_note = false;
        }
        if let Some(listed) = &mut self.listed {
            listed.notes.retain(|row| row.note != *note);
        }
        self.deleted.push(deleted);
        self.show_the_rows();
        self.read_again(cx);
        cx.notify();
    }

    fn undo(&mut self, deleted: Deleted, cx: &mut Context<NotesPage>) {
        self.cant_change = None;
        let restoring = self.connection.update(cx, |connection, cx| {
            connection.restore_note(deleted.what.clone(), cx)
        });
        cx.spawn(async move |page, cx| {
            let restored = restoring.await;
            page.update(cx, |page, cx| match restored {
                Ok(_) => {
                    page.deleted.retain(|own| *own != deleted);
                    page.show_the_rows();
                    page.read_again(cx);
                    cx.notify();
                }
                Err(error) => page.change_failed(&error, cx),
            })
            .ok();
        })
        .detach();
    }

    fn change_failed(&mut self, error: &CallError, cx: &mut Context<NotesPage>) {
        self.cant_change = Some(labels::cant_change(&error.to_string()));
        cx.notify();
    }
}

fn deleted_row(deleted: &Deleted, cx: &Context<NotesPage>) -> AnyElement {
    let palette = cx.palette();
    let own = deleted.clone();
    let undo = button(
        SharedString::from(format!("undo-{}", deleted.what.deleted)),
        UNDO,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "undo-delete".to_string())
    .on_click(cx.listener(move |page, _, _, cx| page.undo(own.clone(), cx)));
    div()
        .debug_selector(|| "deleted-note".to_string())
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .px(px(SIDE))
        .py(px(7.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(labels::deleted(&deleted.title)),
        )
        .child(undo)
        .into_any_element()
}

pub(super) fn title_of(note: &Note) -> String {
    if note.opens() {
        tako_terminal::visible(&note.title)
    } else {
        labels::file_name(note)
    }
}

fn tag_of(note: &Note, cx: &App) -> Option<Div> {
    let text = match note.by? {
        WrittenBy::You => return None,
        WrittenBy::Bot => labels::BOT,
        WrittenBy::Tako => labels::TAKO,
    };
    let palette = cx.palette();
    Some(
        div()
            .debug_selector(|| "written-by".to_string())
            .flex_none()
            .px(px(5.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(hsla(palette.ice))
            .text_role(TextRole::Section, cx)
            .text_color(hsla(palette.tako_blue_text))
            .child(text),
    )
}

fn bottom_line(note: &Note, cx: &App) -> String {
    let parts = [
        labels::who(note),
        first_link(note, cx),
        Some(labels::when(note)).filter(|when| !when.is_empty()),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(DOT)
}

fn first_link(note: &Note, cx: &App) -> Option<String> {
    let in_its_repo = |name: &str| {
        let repo = note.repo.as_ref()?;
        Some(format!("{} {name}", badge_code(&repo.0, cx)))
    };
    let code = note.code.first();
    let code = code.and_then(|path| in_its_repo(&tako_terminal::visible(path)));
    let concept = note.concepts.first().map(|name| labels::concept(name));
    let session = note
        .session
        .as_ref()
        .map(|_| labels::FROM_A_SESSION.to_string());
    let repo = note.repo.as_ref().map(|repo| name_of_repo(repo, cx));
    let repo = repo.and_then(|name| in_its_repo(&name));
    code.or(concept).or(session).or(repo)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn note(id: &str) -> Note {
        Note {
            note: NoteId(id.to_string()),
            path: PathBuf::from(format!("/sample/notes/{id}.md")),
            title: id.to_string(),
            first_words: String::new(),
            by: Some(WrittenBy::You),
            name: None,
            repo: None,
            code: Vec::new(),
            concepts: Vec::new(),
            session: None,
            changed_at: "2026-12-28T10:00:00Z".to_string(),
            error: None,
        }
    }

    fn deleted(title: &str, place: usize) -> Deleted {
        Deleted {
            title: title.to_string(),
            what: DeletedNote {
                deleted: title.to_string(),
            },
            place,
        }
    }

    fn names(rows: &Rows) -> Vec<String> {
        let name = |row: &Row| match row {
            Row::Note(note) => note.title.clone(),
            Row::Deleted(deleted) => format!("-{}", deleted.title),
        };
        rows.shown.iter().map(name).collect()
    }

    #[test]
    fn a_deleted_note_keeps_its_place() {
        let mut rows = Rows::default();
        rows.show(&[note("a"), note("c")], &[deleted("d", 9), deleted("b", 1)]);
        assert_eq!(names(&rows), ["a", "-b", "c", "-d"]);
        assert_eq!(rows.state.item_count(), 4);
    }

    #[test]
    fn the_keys_go_over_a_deleted_note() {
        let mut rows = Rows::default();
        rows.show(&[note("a"), note("c")], &[deleted("b", 1)]);
        let near = |place, step| rows.note_near(place, step).map(|note| note.title.as_str());
        assert_eq!(near(0, 1), Some("c"));
        assert_eq!(near(2, -1), Some("a"));
        assert_eq!(near(2, 1), None);
        assert_eq!(near(0, -1), None);
    }

    #[test]
    fn each_page_is_asked_for_once() {
        let mut rows = Rows::default();
        assert!(rows.asks_for_more(100));
        assert!(!rows.asks_for_more(100));
        rows.show(&[note("a")], &[]);
        assert!(rows.asks_for_more(100));
    }
}
