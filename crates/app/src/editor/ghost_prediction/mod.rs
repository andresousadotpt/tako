mod labels;
mod row;
pub mod setting;
mod your_line;

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use editor_lsp_types::CompletionItem;
use gpui::{App, Context, Entity, Focusable, SharedString, Task, Window};
use gpui_component::Rope;
use gpui_component::input::{EditorState, InputEdit, RopeExt};
use tako_protocol::CallError;
use tako_protocol::ghost_prediction::{
    GhostPrediction, GhostPredictionAskParams, LINES_ABOVE, LINES_BELOW, Predictor,
};

use self::labels::TakeWith;
use self::row::RowUnder;
use self::your_line::{
    Edited, YourLine, are_the_same, indent_of, is_worth_asking, line_after, lines_around, text_of,
};
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::{EditorView, ROW_HEIGHT};

const YOU_PAUSE: Duration = Duration::from_millis(500);
const MOST_FAILURES: usize = 3;

#[derive(Default)]
pub struct GhostPredictions {
    file: Option<FileKey>,
    writing: Option<YourLine>,
    asked: Option<Asked>,
    shown: Option<Ghost>,
    last_edit: Option<Instant>,
    you_took_one: bool,
    failures: usize,
    failure: Option<SharedString>,
    not_in: HashSet<FileKey>,
}

struct Asked {
    line: usize,
    text: String,
    _asking: Task<()>,
}

struct Ghost {
    line: Rc<Cell<usize>>,
    yours: String,
    text: String,
    from: Predictor,
    editor: Entity<EditorState>,
}

impl Ghost {
    fn is_the_same(&self) -> bool {
        are_the_same(&self.yours, &self.text)
    }

    fn follow(&mut self, edits: &[(InputEdit, Rope)], after: &Rope) -> bool {
        let line = line_after(self.line.get(), edits);
        let stays = line.filter(|line| text_of(after, *line).as_ref() == Some(&self.yours));
        if let Some(line) = stays {
            self.line.set(line);
        }
        stays.is_some()
    }
}

impl GhostPredictions {
    fn follow_the_lines(&mut self, edits: &[(InputEdit, Rope)]) {
        self.writing = self.writing.take().and_then(|yours| {
            let line = line_after(yours.line, edits)?;
            Some(YourLine { line, ..yours })
        });
        self.asked = self.asked.take().and_then(|asked| {
            let line = line_after(asked.line, edits)?;
            Some(Asked { line, ..asked })
        });
    }

    fn was_asked(&self, line: usize, text: &str) -> bool {
        let asked = self.asked.as_ref();
        asked.is_some_and(|asked| asked.line == line && asked.text == text)
    }
}

impl EditorView {
    pub(super) fn lines_edited(
        &mut self,
        key: &FileKey,
        edits: &[(InputEdit, Rope)],
        cx: &mut Context<EditorView>,
    ) {
        let now = cx.background_executor().now();
        let Some((_, after)) = edits.last() else {
            return;
        };
        let Some(file) = self.files.get_mut(key) else {
            return;
        };
        let before = std::mem::replace(&mut file.text_before_an_edit, after.clone());
        let caret = file.text.read(cx).cursor_position().line as usize;
        if self.ghost.file.as_ref() != Some(key) {
            return;
        }
        self.ghost.last_edit = Some(now);
        self.ghost.follow_the_lines(edits);
        let stays = self.ghost.shown.as_mut();
        if stays.is_some_and(|ghost| !ghost.follow(edits, after)) {
            self.remove_the_ghost(cx);
        }
        if std::mem::take(&mut self.ghost.you_took_one) {
            self.ghost.writing = None;
            return;
        }
        match Edited::by(edits, caret) {
            Edited::OneLine(line) => self.you_write_on(line, &before, cx),
            Edited::NewLine => {}
            Edited::Something => self.ghost.writing = None,
        }
    }

    fn you_write_on(&mut self, line: usize, before: &Rope, cx: &mut Context<EditorView>) {
        let writing = self.ghost.writing.as_ref();
        if writing.is_some_and(|yours| yours.line == line) {
            return;
        }
        self.finish_your_line(cx);
        self.ghost.writing = Some(YourLine {
            line,
            was: text_of(before, line).unwrap_or_default(),
        });
    }

    pub(super) fn follow_your_line(&mut self, cx: &mut Context<EditorView>) {
        let shown = self.shown_file().map(|file| file.key.clone());
        if shown != self.ghost.file {
            self.remove_the_ghost(cx);
            let not_in = std::mem::take(&mut self.ghost.not_in);
            self.ghost = GhostPredictions {
                file: shown,
                not_in,
                ..GhostPredictions::default()
            };
            return;
        }
        if !self.connection.read(cx).predicts_lines() {
            self.remove_the_ghost(cx);
            self.ghost.asked = None;
        }
        let caret = self.caret_line(cx);
        let writing = self.ghost.writing.as_ref();
        if writing.is_some_and(|yours| Some(yours.line) != caret) {
            self.finish_your_line(cx);
        }
    }

    fn caret_line(&self, cx: &App) -> Option<usize> {
        let file = self.shown_file()?;
        Some(file.text.read(cx).cursor_position().line as usize)
    }

    fn finish_your_line(&mut self, cx: &mut Context<EditorView>) {
        let Some(yours) = self.ghost.writing.take() else {
            return;
        };
        let Some(file) = self.shown_file().filter(|file| self.predicts_in(file, cx)) else {
            return;
        };
        let text = file.now(cx);
        let Some(line) = text_of(&text, yours.line) else {
            return;
        };
        let is_new = line != yours.was && !self.ghost.was_asked(yours.line, &line);
        if is_new && is_worth_asking(&line) {
            self.ask_for_the_line(yours.line, line, &text, cx);
        }
    }

    fn predicts_in(&self, file: &OpenFile, cx: &App) -> bool {
        can_predict_in(file)
            && self.connection.read(cx).predicts_lines()
            && self.ghost.failures < MOST_FAILURES
            && !self.ghost.not_in.contains(&file.key)
    }

    fn ask_for_the_line(
        &mut self,
        line: usize,
        yours: String,
        text: &Rope,
        cx: &mut Context<EditorView>,
    ) {
        let Some(key) = self.ghost.file.clone() else {
            return;
        };
        let (before, after) = lines_around(text, line, LINES_ABOVE, LINES_BELOW);
        let params = GhostPredictionAskParams {
            session: key.session.clone(),
            path: key.path.clone(),
            line: line as u32,
            before,
            after,
        };
        let asking = self
            .connection
            .update(cx, |connection, cx| connection.predict_line(params, cx));
        let waiting = cx.spawn(async move |view, cx| {
            let answer = asking.await;
            while let Ok(Some(rest)) = view.update(cx, |view, cx| view.until_you_pause(cx)) {
                cx.background_executor().timer(rest).await;
            }
            view.update(cx, |view, cx| view.predicted(&key, answer, cx))
                .ok();
        });
        self.ghost.asked = Some(Asked {
            line,
            text: yours,
            _asking: waiting,
        });
    }

    fn until_you_pause(&self, cx: &App) -> Option<Duration> {
        let since = cx.background_executor().now() - self.ghost.last_edit?;
        YOU_PAUSE.checked_sub(since).filter(|rest| !rest.is_zero())
    }

    fn predicted(
        &mut self,
        key: &FileKey,
        answer: Result<GhostPrediction, CallError>,
        cx: &mut Context<EditorView>,
    ) {
        if self.ghost.file.as_ref() != Some(key) {
            return;
        }
        cx.notify();
        match answer {
            Ok(GhostPrediction::Line { text, from }) => {
                self.show_the_ghost(&text, from, cx);
            }
            Ok(GhostPrediction::Nothing) => {}
            Ok(GhostPrediction::NotInThisFile) => {
                self.ghost.not_in.insert(key.clone());
            }
            Err(CallError::Rpc(error)) => {
                self.ghost.failures += 1;
                self.ghost.failure = Some(labels::failed(&error.message).into());
                return;
            }
            Err(error) => {
                tracing::debug!(%error, "no ghost prediction");
                return;
            }
        }
        self.ghost.failures = 0;
        self.ghost.failure = None;
    }

    fn show_the_ghost(&mut self, text: &str, from: Predictor, cx: &mut Context<EditorView>) {
        let (Some(asked), Some(file)) = (&self.ghost.asked, self.shown_file()) else {
            return;
        };
        if text_of(&file.now(cx), asked.line).as_ref() != Some(&asked.text) {
            return;
        }
        let ghost = Ghost {
            line: Rc::new(Cell::new(asked.line)),
            text: format!("{}{}", indent_of(&asked.text), text.trim()),
            yours: asked.text.clone(),
            from,
            editor: file.text.clone(),
        };
        self.remove_the_ghost(cx);
        let row = RowUnder(Rc::clone(&ghost.line));
        ghost.editor.update(cx, |state, cx| {
            state.set_spacer_provider(Some(Rc::new(row)), cx);
        });
        keep_the_text_in_place(&ghost, -ROW_HEIGHT, cx);
        self.ghost.shown = Some(ghost);
    }

    fn remove_the_ghost(&mut self, cx: &mut Context<EditorView>) {
        let Some(ghost) = self.ghost.shown.take() else {
            return;
        };
        ghost
            .editor
            .update(cx, |state, cx| state.set_spacer_provider(None, cx));
        keep_the_text_in_place(&ghost, ROW_HEIGHT, cx);
        cx.notify();
    }

    pub(super) fn tab_takes_the_line(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let your_line = self.ghost.shown.as_ref().map(|ghost| ghost.line.get());
        let is_there = your_line.is_some() && your_line == self.caret_line(cx);
        if is_there && self.has_only_your_caret(window, cx) && self.take_the_line(window, cx) {
            cx.stop_propagation();
        }
    }

    pub(super) fn escape_removes_the_ghost(
        &mut self,
        window: &Window,
        cx: &mut Context<EditorView>,
    ) {
        if self.ghost.shown.is_some() && self.has_only_your_caret(window, cx) {
            self.remove_the_ghost(cx);
            cx.stop_propagation();
        }
    }

    fn has_only_your_caret(&self, window: &Window, cx: &App) -> bool {
        self.shown_file().is_some_and(|file| {
            let state = file.text.read(cx);
            let selections = state.selections();
            let is_one_caret = selections.len() == 1 && selections[0].0.is_empty();
            is_one_caret && state.focus_handle(cx).is_focused(window)
        })
    }

    fn take_the_line(&mut self, window: &mut Window, cx: &mut Context<EditorView>) -> bool {
        let ghost = self.ghost.shown.as_ref();
        let Some(ghost) = ghost.filter(|ghost| !ghost.is_the_same()) else {
            return false;
        };
        let (line, editor) = (ghost.line.get(), ghost.editor.clone());
        let theirs = CompletionItem {
            label: ghost.text.clone(),
            ..CompletionItem::default()
        };
        if let Some(file) = self.ghost.file.as_ref()
            && let Some(file) = self.files.get_mut(file)
        {
            file.tako_put_in.push(theirs.label.to_string());
        }
        self.remove_the_ghost(cx);
        self.ghost.you_took_one = true;
        editor.update(cx, |state, cx| {
            let start = state.text().line_start_offset(line);
            let end = start + text_of(state.text(), line).map_or(0, |yours| yours.len());
            state.insert_completion(&theirs, start..end, window, cx);
        });
        true
    }

    pub fn ghost_note(&self, file: &OpenFile, cx: &App) -> Option<SharedString> {
        if !can_predict_in(file) {
            return None;
        }
        Some(if !self.connection.read(cx).predicts_lines() {
            labels::OFF.into()
        } else if self.ghost.not_in.contains(&file.key) {
            labels::NOT_IN_THIS_FILE.into()
        } else if self.ghost.failures >= MOST_FAILURES {
            labels::STOPPED.into()
        } else {
            self.ghost.failure.clone().unwrap_or(labels::ON.into())
        })
    }

    #[cfg(test)]
    pub fn shown_ghost(&self, cx: &App) -> Option<(usize, String, String)> {
        let ghost = self.ghost.shown.as_ref()?;
        let chip = self.chip_of(ghost, cx);
        Some((ghost.line.get(), ghost.text.clone(), chip))
    }

    fn chip_of(&self, ghost: &Ghost, cx: &App) -> String {
        if ghost.is_the_same() {
            return labels::same(&ghost.from);
        }
        let is_on_your_line = self.caret_line(cx) == Some(ghost.line.get());
        let with = if is_on_your_line {
            TakeWith::Tab
        } else {
            TakeWith::Click
        };
        labels::take(&ghost.from, with)
    }
}

fn can_predict_in(file: &OpenFile) -> bool {
    !(file.language.is_markdown() || file.mode.is_plain || file.is_read_only())
}

fn keep_the_text_in_place(ghost: &Ghost, by: f32, cx: &mut Context<EditorView>) {
    ghost.editor.update(cx, |state, cx| {
        if ghost.line.get() < state.cursor_position().line as usize {
            state.set_scroll_y_f64(state.scroll_y_f64() + f64::from(by), cx);
        }
    });
}
