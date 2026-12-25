use std::ops::Range;

use editor_lsp_types::{InlayHint, InlayHintKind, InlayHintLabel};
use gpui::{App, Context, Task, Window};
use gpui_component::Rope;
use gpui_component::input::InlayHintProvider;
use tako_protocol::language_server::{Hint, HintKind, LanguageServerHintsParams};
use tako_terminal::visible;

use super::{LineDetail, WhatToAsk, keep_the_old_ones};
use crate::editor::language_server::hover::Hooks;
use crate::editor::language_server::places::position_of;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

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

    fn find_hints(
        &mut self,
        file: &FileKey,
        text: &Rope,
        cx: &mut Context<EditorView>,
    ) -> Task<gpui::Result<Vec<InlayHint>>> {
        let lines = match self.what_to_ask(LineDetail::Hints, file, cx) {
            WhatToAsk::About(lines) => lines,
            WhatToAsk::KeepTheOldOnes => return Task::ready(keep_the_old_ones()),
            WhatToAsk::ItShowsNone => return Task::ready(Ok(Vec::new())),
        };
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
