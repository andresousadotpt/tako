use std::ops::Range;

use gpui::{App, Context, Task};
use gpui_component::input::{
    RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, RopeExt,
};
use tako_protocol::language_server::{LanguageServerSameSymbolParams, TextSpan};

use super::places::{offset_of, place_at};
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::EditorView;
use crate::theme::{TakoTheme, hsla};

pub struct LitSymbol {
    edits: u64,
    spans: Vec<Range<usize>>,
    lit: Option<RangeDecorationCollection>,
    _asking: Option<Task<()>>,
}

impl LitSymbol {
    fn is_about(&self, caret: usize, edits: u64) -> bool {
        let has_the_caret = |span: &Range<usize>| span.start <= caret && caret <= span.end;
        self.edits == edits && self.spans.iter().any(has_the_caret)
    }

    fn unlight(self, cx: &mut App) {
        if let Some(lit) = self.lit {
            lit.dispose(cx);
        }
    }
}

fn is_about_the_caret(file: &OpenFile, cx: &App) -> bool {
    let caret = file.text.read(cx).cursor();
    let edits = file.symbols.edits();
    let lit = file.same_symbol.as_ref();
    lit.is_some_and(|lit| lit.is_about(caret, edits))
}

impl EditorView {
    pub(in crate::editor) fn unlight_what_you_left(
        &mut self,
        key: &FileKey,
        cx: &mut Context<EditorView>,
    ) {
        let left = self
            .files
            .get_mut(key)
            .filter(|file| !is_about_the_caret(file, cx))
            .and_then(|file| file.same_symbol.take());
        if let Some(left) = left {
            left.unlight(cx);
        }
    }

    pub(in crate::editor) fn unlight_every_symbol(&mut self, cx: &mut Context<EditorView>) {
        for file in self.files.iter_mut() {
            if let Some(lit) = file.same_symbol.take() {
                lit.unlight(cx);
            }
        }
    }

    pub(in crate::editor) fn light_the_same_symbol(
        &mut self,
        key: &FileKey,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.files.get(key) else {
            return;
        };
        if is_about_the_caret(file, cx) || !self.a_server_can_answer(cx) {
            return;
        }
        let (text, caret) = (file.now(cx), file.text.read(cx).cursor());
        let Some(word) = text.word_range(caret) else {
            return;
        };
        let (edits, asked_about) = (file.symbols.edits(), key.clone());
        let Some(reading) = self.read_the_syntax(key, cx) else {
            return;
        };
        let (asked_word, at) = (word.clone(), place_at(&text, word.start));
        let asking = cx.spawn(async move |view, cx| {
            let is_a_name = reading
                .await
                .is_some_and(|syntax| syntax.is_a_name(&asked_word));
            if !is_a_name {
                return;
            }
            let asking = view.update(cx, |view, cx| {
                let path = asked_about.path.clone();
                view.ask_about_the_text(
                    &asked_about.path,
                    move |version, connection, cx| {
                        let params = LanguageServerSameSymbolParams { path, version, at };
                        connection.same_symbol(params, cx)
                    },
                    cx,
                )
            });
            let Ok(Some(asking)) = asking else {
                return;
            };
            let Some((version, found)) = asking.await else {
                return;
            };
            if found.version == version {
                view.update(cx, |view, cx| {
                    view.found_the_same_symbol(&asked_about, &found.spans, cx)
                })
                .ok();
            }
        });
        if let Some(file) = self.files.get_mut(key) {
            file.same_symbol = Some(LitSymbol {
                edits,
                spans: vec![word],
                lit: None,
                _asking: Some(asking),
            });
        }
    }

    fn found_the_same_symbol(
        &mut self,
        key: &FileKey,
        found: &[TextSpan],
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.files.get(key) else {
            return;
        };
        if !is_about_the_caret(file, cx) || found.len() < 2 {
            return;
        }
        let (text, state) = (file.now(cx), file.text.clone());
        let spans: Vec<Range<usize>> = found
            .iter()
            .map(|span| offset_of(&text, span.start)..offset_of(&text, span.end))
            .collect();
        let gray = hsla(cx.palette().nav_highlight);
        let shown = spans.iter().map(|span| {
            RangeDecoration::new(span.clone())
                .with_style(RangeDecorationStyle::Fill)
                .with_color(gray)
        });
        let shown = shown.collect();
        let lit = state.update(cx, |state, cx| {
            state.create_range_decorations_collection(shown, cx)
        });
        if let Some(file) = self.files.get_mut(key) {
            file.same_symbol = Some(LitSymbol {
                edits: file.symbols.edits(),
                spans,
                lit: Some(lit),
                _asking: None,
            });
        }
    }

    #[cfg(test)]
    pub fn same_symbol_text(&self, cx: &App) -> Vec<String> {
        let Some(file) = self.shown_file() else {
            return Vec::new();
        };
        let lit = file.same_symbol.as_ref().filter(|lit| lit.lit.is_some());
        let text = file.now(cx);
        let spans = lit.into_iter().flat_map(|lit| &lit.spans);
        spans
            .map(|span| {
                let line = place_at(&text, span.start).line + 1;
                format!("{line} {}", text.slice(span.clone()))
            })
            .collect()
    }
}
