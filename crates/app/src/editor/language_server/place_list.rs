use std::ops::Range;
use std::path::Path;

use gpui::{App, Context, FocusHandle, KeyDownEvent, ScrollStrategy, Window};
use gpui_component::VirtualListScrollHandle;
use gpui_component::input::{RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use tako_protocol::language_server::PlaceKind;

use super::asked::AskedAt;
use super::go_to::{Asked, Asking};
use super::labels;
use super::place_rows::{PlaceRows, Row};
use crate::editor::line_colors::LineColors;
use crate::editor::view::{EditorView, Failure};
use crate::theme::{TakoTheme, hsla};

pub struct PlaceList {
    pub(super) asked: Asked,
    pub(super) kind: PlaceKind,
    pub(super) content: Content,
    pub(super) focus: FocusHandle,
}

pub enum Content {
    Waiting,
    None,
    Failed { has_stopped: bool },
    Found(Box<Found>),
}

pub struct Found {
    pub(super) rows: PlaceRows,
    pub(super) picked: usize,
    pub(super) colors: LineColors,
    pub(super) scroll: VirtualListScrollHandle,
}

pub struct LitName {
    name: RangeDecorationCollection,
}

impl Content {
    pub fn found(rows: PlaceRows) -> Content {
        Content::Found(Box::new(Found {
            rows,
            picked: 0,
            colors: LineColors::default(),
            scroll: VirtualListScrollHandle::new(),
        }))
    }
}

impl Found {
    fn pick(&mut self, place: usize) {
        self.picked = place;
        let row = self.rows.row_of(place);
        let is_first_of_its_file =
            matches!(self.rows.rows.get(row.wrapping_sub(1)), Some(Row::File(_)));
        let from = if is_first_of_its_file { row - 1 } else { row };
        self.scroll.scroll_to_item(from, ScrollStrategy::Nearest);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    fn move_by(&mut self, step: isize) {
        let last = self.rows.places().len().saturating_sub(1);
        self.pick(self.picked.saturating_add_signed(step).min(last));
    }
}

impl PlaceList {
    fn found(&self) -> Option<&Found> {
        match &self.content {
            Content::Found(found) => Some(found),
            Content::Waiting | Content::None | Content::Failed { .. } => None,
        }
    }

    fn found_mut(&mut self) -> Option<&mut Found> {
        match &mut self.content {
            Content::Found(found) => Some(found),
            Content::Waiting | Content::None | Content::Failed { .. } => None,
        }
    }

    pub(super) fn count(&self) -> Option<String> {
        let rows = &self.found()?.rows;
        Some(labels::place_count(
            rows.total,
            rows.places().len(),
            rows.files(),
        ))
    }
}

impl EditorView {
    pub(super) fn waits_in_the_list(&self) -> bool {
        let list = self.language.list.as_ref();
        list.is_some_and(|list| matches!(list.content, Content::Waiting))
    }

    pub(super) fn show_list(
        &mut self,
        asked: Asked,
        kind: PlaceKind,
        content: Content,
        cx: &mut Context<EditorView>,
    ) {
        self.unlight_the_name(cx);
        self.forget_the_problem_list();
        self.forget_the_calls();
        self.language.list = Some(PlaceList {
            asked,
            kind,
            content,
            focus: cx.focus_handle(),
        });
        cx.notify();
    }

    pub(super) fn close_a_waiting_list(&mut self, cx: &mut Context<EditorView>) {
        if self.waits_in_the_list() {
            self.language.list = None;
            cx.notify();
        }
    }

    pub(super) fn close_list(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        self.forget_the_list(cx);
        self.focus_the_text(window, cx);
    }

    pub(in crate::editor) fn forget_the_list(&mut self, cx: &mut Context<EditorView>) {
        self.language.asking = None;
        self.language.list = None;
        self.unlight_the_name(cx);
        cx.notify();
    }

    pub(super) fn end_what_you_asked_in(&mut self, path: &Path) {
        let is_in_it = |asked: &Asked| asked.at.file.path == path;
        let asks_there = |asking: &Asking| is_in_it(&asking.asked);
        if self.language.asking.as_ref().is_some_and(asks_there) {
            self.language.asking = None;
        }
        let list = self.language.list.as_ref();
        if list.is_some_and(|list| list.found().is_none() && is_in_it(&list.asked)) {
            self.language.list = None;
        }
        self.end_the_calls_you_asked_in(path);
    }

    pub(super) fn shown_list(&self) -> Option<&PlaceList> {
        let list = self.language.list.as_ref()?;
        self.is_in_session(&list.asked.at.file.session)
            .then_some(list)
    }

    pub(super) fn show_the_caret_and_focus_the_rows(
        &self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if let Some(list) = self.shown_list().filter(|list| list.found().is_some()) {
            self.focus_and_show_the_caret(list.focus.clone(), window, cx);
        }
    }

    pub(super) fn focus_and_show_the_caret(
        &self,
        rows: FocusHandle,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        rows.focus(window, cx);
        cx.on_next_frame(window, move |view, window, cx| {
            if !rows.is_focused(window) {
                return;
            }
            if let Some(file) = view.shown_file() {
                file.text.clone().update(cx, |state, cx| {
                    let caret = state.cursor_position();
                    state.set_cursor_position(caret, window, cx);
                });
            }
            rows.focus(window, cx);
        });
    }

    pub(super) fn found_list_mut(&mut self) -> Option<&mut Found> {
        self.language.list.as_mut()?.found_mut()
    }

    pub(super) fn key_pressed_in_the_list(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(found) = self.found_list_mut() else {
            return;
        };
        match event.keystroke.key.as_str() {
            "up" => found.move_by(-1),
            "down" => found.move_by(1),
            "enter" => {
                let picked = found.picked;
                self.open_from_the_list(picked, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn open_from_the_list(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(found) = self.found_list_mut() else {
            return;
        };
        found.pick(index);
        let place = found.rows.places().get(index).cloned();
        if let Some(place) = place {
            self.open_and_light_place(&place, window, cx);
        }
        cx.notify();
    }

    pub(in crate::editor) fn light_the_name(
        &mut self,
        name: Range<usize>,
        cx: &mut Context<EditorView>,
    ) {
        let lit = RangeDecoration::new(name)
            .with_style(RangeDecorationStyle::Fill)
            .with_color(hsla(cx.palette().ice_strong));
        let Some(text) = self.shown_file().map(|file| file.text.clone()) else {
            return;
        };
        let name = text.update(cx, |state, cx| {
            state.create_range_decorations_collection(vec![lit], cx)
        });
        self.language.lit_name = Some(LitName { name });
    }

    pub(in crate::editor) fn unlight_the_name(&mut self, cx: &mut App) {
        if let Some(lit) = self.language.lit_name.take() {
            lit.name.dispose(cx);
        }
    }

    pub(super) fn ask_again(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(list) = self.shown_list() else {
            return;
        };
        let asked = list.asked.clone();
        let starting = self.start_a_failed_server(&asked.at, cx);
        cx.spawn_in(window, async move |view, cx| {
            if let Some(starting) = starting {
                starting.await;
            }
            view.update_in(cx, |view, window, cx| view.ask(asked, window, cx))
                .ok();
        })
        .detach();
    }

    pub(super) fn ask_an_agent_about_the_list(&self, cx: &mut Context<EditorView>) {
        let Some(list) = self.shown_list() else {
            return;
        };
        let why = self
            .server_of(&list.asked.at.file.path, cx)
            .map(|server| labels::why_no_answer(server.language, self.list_says_it_stopped()));
        self.ask_an_agent_why(&list.asked.at, labels::cant_find(list.kind), why, cx);
    }

    pub(super) fn ask_an_agent_why(
        &self,
        asked: &AskedAt,
        what_failed: String,
        why: Option<String>,
        cx: &mut Context<EditorView>,
    ) {
        let file = self.files.get(&asked.file);
        let message = [Some(what_failed), why];
        let failure = Failure {
            path: &asked.file.path,
            place: file.and_then(|file| file.disk.place.as_ref()),
            message: message.map(Option::unwrap_or_default).join(". ").into(),
        };
        self.ask_an_agent_about(&failure, cx);
    }

    fn list_says_it_stopped(&self) -> bool {
        let list = self.shown_list();
        list.is_some_and(|list| matches!(list.content, Content::Failed { has_stopped: true }))
    }

    #[cfg(test)]
    pub fn find_implementations(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let kind = super::go_to::Wanted::Only(PlaceKind::Implementation);
        self.go_to_from_here(kind, window, cx);
    }

    #[cfg(test)]
    pub fn make_the_list_wait(&mut self, cx: &mut Context<EditorView>) {
        if let Some(list) = &mut self.language.list {
            list.content = Content::Waiting;
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn list_text(&self) -> Option<Vec<String>> {
        let list = self.shown_list()?;
        let head = format!("{} {}", labels::places_of(list.kind), list.asked.at.name);
        let head = [Some(head), list.count()].into_iter().flatten();
        let head: Vec<String> = head.collect();
        let rows = list.found().into_iter().flat_map(|found| {
            found.rows.rows.iter().map(|row| match row {
                Row::File(file) => format!("{} {}", file.path, file.places),
                Row::Place(index) => {
                    let place = &found.rows.places()[*index];
                    let mark = if found.picked == *index { "> " } else { "  " };
                    format!("{mark}{} {}", place.at.line + 1, place.text)
                }
            })
        });
        Some([head.join(", ")].into_iter().chain(rows).collect())
    }
}
