pub mod setting;

use std::ops::Range;

use editor_lsp_types::{InlayHint, InlayHintKind, InlayHintLabel};
use gpui::{App, Context, Pixels, Task, Window};
use gpui_component::Rope;
use gpui_component::input::{EditorState, InlayHintProvider};
use tako_protocol::CallError;
use tako_protocol::language_server::{
    Hint, HintKind, LanguageServerHintsParams, LineRange, ServerState,
};
use tako_terminal::visible;

use super::hover::Hooks;
use super::places::position_of;
use crate::connection::ServerKey;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

#[derive(Debug, Clone, Default, PartialEq)]
enum Wanted {
    #[default]
    Nothing,
    ForTheLinesInView {
        scrolled_to: Pixels,
        height: Pixels,
        changes: u64,
    },
}

#[derive(Default)]
pub struct LineHints {
    wanted: Wanted,
    asked_at: Option<u64>,
    changes: u64,
}

fn lines_in_view(state: &EditorState) -> Option<LineRange> {
    let Range { start, end } = state.visible_row_range()?;
    let last = end.checked_sub(1).filter(|last| start <= *last)?;
    Some(LineRange {
        first: start as u32,
        last: last as u32,
    })
}

fn drawn(hint: &Hint, text: &Rope) -> InlayHint {
    InlayHint {
        position: position_of(text, hint.at),
        label: InlayHintLabel::String(visible(&hint.text).to_string()),
        kind: Some(match hint.kind {
            HintKind::Type => InlayHintKind::TYPE,
            HintKind::ParameterName => InlayHintKind::PARAMETER,
        }),
        text_edits: None,
        tooltip: None,
        padding_left: None,
        padding_right: None,
        data: None,
    }
}

fn keep_the_old_ones() -> gpui::Result<Vec<InlayHint>> {
    Err(CallError::Closed.into())
}

impl InlayHintProvider for Hooks {
    fn inlay_hints(
        &self,
        text: &Rope,
        _: Range<usize>,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<gpui::Result<Vec<InlayHint>>> {
        self.view
            .update(cx, |view, cx| view.find_hints(&self.file, text, cx))
            .unwrap_or_else(|gone| Task::ready(Err(gone)))
    }
}

impl EditorView {
    pub(in crate::editor) fn shows_inlay_hints(&self, cx: &App) -> bool {
        self.connection.read(cx).shows_inlay_hints()
    }

    pub(in crate::editor) fn switch_the_inlay_hints(&mut self, cx: &mut Context<EditorView>) {
        self.connection.update(cx, |connection, cx| {
            connection.show_inlay_hints(!connection.shows_inlay_hints(), cx);
        });
    }

    fn wanted_hints(&self, cx: &App) -> Option<Wanted> {
        let server = self.shown_server(cx);
        let Some(server) = server.filter(|_| self.shows_inlay_hints(cx)) else {
            return Some(Wanted::Nothing);
        };
        match server.state {
            ServerState::Running => {
                let state = self.shown_file()?.text.read(cx);
                Some(Wanted::ForTheLinesInView {
                    scrolled_to: state.scroll_offset().y,
                    height: state.input_bounds().size.height,
                    changes: self.shown_link()?.hints.changes,
                })
            }
            ServerState::Starting | ServerState::Stopped => None,
            _ => Some(Wanted::Nothing),
        }
    }

    pub(super) fn follow_the_hints(&mut self, cx: &mut Context<EditorView>) {
        let Some(wanted) = self.wanted_hints(cx) else {
            return;
        };
        let Some(file) = self.shown_file() else {
            self.language.hints_show_in = None;
            return;
        };
        let (path, state) = (file.key.path.clone(), file.text.clone());
        let Some(link) = self.language.links.get_mut(&path) else {
            return;
        };
        let shows_now = Some(state.entity_id());
        let came_back = std::mem::replace(&mut self.language.hints_show_in, shows_now) != shows_now;
        if link.hints.wanted == wanted && !came_back {
            return;
        }
        link.hints.wanted = wanted;
        state.update(cx, |state, cx| state.refresh(cx));
    }

    pub(super) fn hints_changed(&mut self, server: &ServerKey, cx: &mut Context<EditorView>) {
        let shown = self.shown_link();
        let shows_older_hints = shown.is_some_and(|link| {
            link.server.as_ref() == Some(server)
                && link.hints.asked_at == Some(link.sync.edits_seen())
        });
        if shows_older_hints {
            self.ask_for_the_hints_again(cx);
        }
    }

    pub(super) fn ask_for_the_hints_again(&mut self, cx: &mut Context<EditorView>) {
        let path = self.shown_file().map(|file| file.key.path.clone());
        let link = path.and_then(|path| self.language.links.get_mut(&path));
        if let Some(link) = link {
            link.hints.changes += 1;
            self.follow_the_hints(cx);
        }
    }

    fn find_hints(
        &mut self,
        file: &FileKey,
        text: &Rope,
        cx: &mut Context<EditorView>,
    ) -> Task<gpui::Result<Vec<InlayHint>>> {
        let Some(link) = self.language.links.get(&file.path) else {
            return Task::ready(keep_the_old_ones());
        };
        if link.hints.wanted == Wanted::Nothing {
            return Task::ready(Ok(Vec::new()));
        }
        let edits_seen = link.sync.edits_seen();
        let server = self.server_of(&file.path, cx);
        let is_running = server.is_some_and(|server| server.state == ServerState::Running);
        let shown = self.shown_file().filter(|shown| shown.key == *file);
        let lines = shown
            .filter(|_| is_running)
            .and_then(|shown| lines_in_view(shown.text.read(cx)));
        let Some(lines) = lines else {
            return Task::ready(keep_the_old_ones());
        };
        if let Some(link) = self.language.links.get_mut(&file.path) {
            link.hints.asked_at = Some(edits_seen);
        }
        let path = file.path.clone();
        let asking = self.ask_about_the_text(
            &file.path,
            move |version, connection, cx| {
                let params = LanguageServerHintsParams {
                    path,
                    version,
                    lines,
                };
                connection.find_hints(params, cx)
            },
            cx,
        );
        let text = text.clone();
        cx.spawn(async move |_, _| {
            let found = match asking {
                Some(asking) => asking.await,
                None => None,
            };
            let Some((_, found)) = found.filter(|(version, found)| found.version == *version)
            else {
                return keep_the_old_ones();
            };
            Ok(found.hints.iter().map(|hint| drawn(hint, &text)).collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::TextPlace;

    use super::*;

    #[test]
    fn a_hint_shows_its_hidden_characters_and_counts_in_characters() {
        let hint = |kind| Hint {
            at: TextPlace { line: 0, column: 8 },
            text: ": a\u{202e}b".to_string(),
            kind,
        };
        let text = Rope::from("let \u{1f419} = 1\n");
        let of_a_type = drawn(&hint(HintKind::Type), &text);
        let InlayHintLabel::String(label) = of_a_type.label else {
            panic!("a hint is one text");
        };
        assert_eq!(label, ": a<U+202E>b");
        assert_eq!(
            of_a_type.position,
            position_of(&text, hint(HintKind::Type).at)
        );
        assert_eq!(of_a_type.kind, Some(InlayHintKind::TYPE));
        let of_a_name = drawn(&hint(HintKind::ParameterName), &text);
        assert_eq!(of_a_name.kind, Some(InlayHintKind::PARAMETER));
    }
}
