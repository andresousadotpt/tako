use std::ops::Range;

use editor_lsp_types::{SemanticToken, SemanticTokenType, SemanticTokens, SemanticTokensLegend};
use gpui::{App, Context, Task, Window};
use gpui_component::Rope;
use gpui_component::input::DocumentRangeSemanticTokensProvider;
use tako_protocol::language_server::{
    ColoredName, LanguageServerColorsParams, LineRange, NameKind,
};

use super::{LineDetail, WhatToAsk, keep_the_old_ones};
use crate::editor::language_server::hover::Hooks;
use crate::editor::language_server::places::position_of;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

const NAMES_IN_THE_THEME: [&str; 3] = ["type", "number", "function"];

fn place_in_the_theme(kind: NameKind) -> u32 {
    match kind {
        NameKind::Type => 0,
        NameKind::Constant => 1,
        NameKind::Function => 2,
    }
}

fn with_a_screen_around(lines: LineRange) -> LineRange {
    let height = lines.last - lines.first + 1;
    LineRange {
        first: lines.first.saturating_sub(height),
        last: lines.last.saturating_add(height),
    }
}

fn drawn(names: &[ColoredName], text: &Rope) -> SemanticTokens {
    let mut before = position_of(text, Default::default());
    let data = names.iter().map(|name| {
        let start = position_of(text, name.span.start);
        let end = position_of(text, name.span.end);
        let delta_line = start.line.saturating_sub(before.line);
        let from = if delta_line == 0 { before.character } else { 0 };
        before = start;
        SemanticToken {
            delta_line,
            delta_start: start.character.saturating_sub(from),
            length: end.character.saturating_sub(start.character),
            token_type: place_in_the_theme(name.kind),
            token_modifiers_bitset: 0,
        }
    });
    SemanticTokens {
        result_id: None,
        data: data.collect(),
    }
}

impl DocumentRangeSemanticTokensProvider for Hooks {
    fn legend(&self) -> SemanticTokensLegend {
        SemanticTokensLegend {
            token_types: NAMES_IN_THE_THEME.map(SemanticTokenType::new).to_vec(),
            token_modifiers: Vec::new(),
        }
    }

    fn semantic_tokens(
        &self,
        text: &Rope,
        _: Range<usize>,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<gpui::Result<SemanticTokens>> {
        self.view
            .update(cx, |view, cx| view.find_colors(&self.file, text, cx))
            .unwrap_or_else(|gone| Task::ready(Err(gone)))
    }
}

impl EditorView {
    fn find_colors(
        &mut self,
        file: &FileKey,
        text: &Rope,
        cx: &mut Context<EditorView>,
    ) -> Task<gpui::Result<SemanticTokens>> {
        let lines = match self.what_to_ask(LineDetail::Colors, file, cx) {
            WhatToAsk::About(lines) => with_a_screen_around(lines),
            WhatToAsk::KeepTheOldOnes => return Task::ready(keep_the_old_ones()),
            WhatToAsk::ItShowsNone => return Task::ready(Ok(SemanticTokens::default())),
        };
        let path = file.path.clone();
        let asking = self.ask_about_the_text(
            &file.path,
            move |version, connection, cx| {
                let params = LanguageServerColorsParams {
                    path,
                    version,
                    lines,
                };
                connection.find_colors(params, cx)
            },
            cx,
        );
        let text = text.clone();
        cx.spawn(async move |_, _| {
            let found = match asking {
                Some(asking) => asking.await,
                None => None,
            };
            match found.filter(|(version, found)| found.version == *version) {
                Some((_, found)) => Ok(drawn(&found.names, &text)),
                None => keep_the_old_ones(),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::{TextPlace, TextSpan};

    use super::*;

    fn name(line: u32, start: u32, end: u32, kind: NameKind) -> ColoredName {
        ColoredName {
            span: TextSpan {
                start: TextPlace {
                    line,
                    column: start,
                },
                end: TextPlace { line, column: end },
            },
            kind,
        }
    }

    #[test]
    fn each_name_counts_from_the_one_before_it() {
        let text = Rope::from("/* é */ MAX retry\n  Box retry\n");
        let names = [
            name(0, 9, 12, NameKind::Constant),
            name(0, 13, 18, NameKind::Function),
            name(1, 2, 5, NameKind::Type),
            name(1, 6, 11, NameKind::Function),
        ];
        let tokens = drawn(&names, &text).data.into_iter();
        let drawn: Vec<_> = tokens
            .map(|token| {
                let kind = NAMES_IN_THE_THEME[token.token_type as usize];
                (token.delta_line, token.delta_start, token.length, kind)
            })
            .collect();
        assert_eq!(
            drawn,
            [
                (0, 8, 3, "number"),
                (0, 4, 5, "function"),
                (1, 2, 3, "type"),
                (0, 4, 5, "function"),
            ]
        );
    }

    #[test]
    fn a_screen_above_and_below_is_asked_for_too() {
        let around = |first, last| {
            let lines = with_a_screen_around(LineRange { first, last });
            (lines.first, lines.last)
        };
        assert_eq!(around(100, 139), (60, 179));
        assert_eq!(around(0, 39), (0, 79));
    }
}
