mod colors;
mod hints;
pub mod setting;

use std::ops::Range;

use gpui::{App, Context, Pixels};
use gpui_component::input::EditorState;
use tako_protocol::CallError;
use tako_protocol::language_server::{LineRange, ServerState};

use crate::connection::ServerKey;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineDetail {
    Hints,
    Colors,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShownDetails {
    pub hints: bool,
    pub colors: bool,
}

impl ShownDetails {
    fn has(self, detail: LineDetail) -> bool {
        match detail {
            LineDetail::Hints => self.hints,
            LineDetail::Colors => self.colors,
        }
    }

    fn is_empty(self) -> bool {
        self == ShownDetails::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
enum Wanted {
    #[default]
    Nothing,
    ForTheLinesInView {
        details: ShownDetails,
        scrolled_to: Pixels,
        height: Pixels,
        changes: u64,
    },
}

impl Wanted {
    fn has(&self, detail: LineDetail) -> bool {
        match self {
            Wanted::Nothing => false,
            Wanted::ForTheLinesInView { details, .. } => details.has(detail),
        }
    }
}

#[derive(Default)]
pub struct LineDetails {
    wanted: Wanted,
    changes: u64,
    hints_asked_at: Option<u64>,
    colors_asked_at: Option<u64>,
}

impl LineDetails {
    fn asked_at(&mut self, detail: LineDetail) -> &mut Option<u64> {
        match detail {
            LineDetail::Hints => &mut self.hints_asked_at,
            LineDetail::Colors => &mut self.colors_asked_at,
        }
    }
}

enum WhatToAsk {
    ItShowsNone,
    KeepTheOldOnes,
    About(LineRange),
}

fn lines_in_view(state: &EditorState) -> Option<LineRange> {
    let Range { start, end } = state.visible_row_range()?;
    let last = end.checked_sub(1).filter(|last| start <= *last)?;
    Some(LineRange {
        first: start as u32,
        last: last as u32,
    })
}

fn keep_the_old_ones<T>() -> gpui::Result<T> {
    Err(CallError::Closed.into())
}

impl EditorView {
    fn wanted_details(&self, cx: &App) -> Option<Wanted> {
        let details = self.connection.read(cx).shown_line_details();
        let server = self.shown_server(cx).filter(|_| !details.is_empty());
        let Some(server) = server else {
            return Some(Wanted::Nothing);
        };
        match server.state {
            ServerState::Running => {
                let state = self.shown_file()?.text.read(cx);
                Some(Wanted::ForTheLinesInView {
                    details,
                    scrolled_to: state.scroll_offset().y,
                    height: state.input_bounds().size.height,
                    changes: self.shown_link()?.details.changes,
                })
            }
            ServerState::Starting | ServerState::Stopped => None,
            _ => Some(Wanted::Nothing),
        }
    }

    pub(super) fn follow_the_line_details(&mut self, cx: &mut Context<EditorView>) {
        let Some(wanted) = self.wanted_details(cx) else {
            return;
        };
        let Some(file) = self.shown_file() else {
            self.language.details_show_in = None;
            return;
        };
        let (path, state) = (file.key.path.clone(), file.text.clone());
        let Some(link) = self.language.links.get_mut(&path) else {
            return;
        };
        let shows_now = Some(state.entity_id());
        let showed_before = std::mem::replace(&mut self.language.details_show_in, shows_now);
        if link.details.wanted == wanted && showed_before == shows_now {
            return;
        }
        link.details.wanted = wanted;
        state.update(cx, |state, cx| state.refresh(cx));
    }

    pub(super) fn line_details_changed(
        &mut self,
        detail: LineDetail,
        server: &ServerKey,
        cx: &mut Context<EditorView>,
    ) {
        let path = self.shown_file().map(|file| file.key.path.clone());
        let link = path.and_then(|path| self.language.links.get_mut(&path));
        let shows_older_ones = link.is_some_and(|link| {
            let edits_seen = link.sync.edits_seen();
            link.server.as_ref() == Some(server)
                && *link.details.asked_at(detail) == Some(edits_seen)
        });
        if shows_older_ones {
            self.ask_for_the_line_details_again(cx);
        }
    }

    pub(super) fn ask_for_the_line_details_again(&mut self, cx: &mut Context<EditorView>) {
        let path = self.shown_file().map(|file| file.key.path.clone());
        let link = path.and_then(|path| self.language.links.get_mut(&path));
        if let Some(link) = link {
            link.details.changes += 1;
            self.follow_the_line_details(cx);
        }
    }

    fn what_to_ask(&mut self, detail: LineDetail, file: &FileKey, cx: &App) -> WhatToAsk {
        let Some(link) = self.language.links.get(&file.path) else {
            return WhatToAsk::KeepTheOldOnes;
        };
        if !link.details.wanted.has(detail) {
            return WhatToAsk::ItShowsNone;
        }
        let server = self.server_of(&file.path, cx);
        let is_running = server.is_some_and(|server| server.state == ServerState::Running);
        let shown = self.shown_file().filter(|shown| shown.key == *file);
        let lines = shown
            .filter(|_| is_running)
            .and_then(|shown| lines_in_view(shown.text.read(cx)));
        let Some(lines) = lines else {
            return WhatToAsk::KeepTheOldOnes;
        };
        if let Some(link) = self.language.links.get_mut(&file.path) {
            *link.details.asked_at(detail) = Some(link.sync.edits_seen());
        }
        WhatToAsk::About(lines)
    }
}
