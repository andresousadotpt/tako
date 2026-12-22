use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Context, Div, InteractiveElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Task, WeakEntity, Window, px,
};
use gpui_component::Rope;
use gpui_component::input::{LineDecoration, LineDecorationProvider};
use tako_protocol::arm::ArmId;

use crate::actions::CloseWindow;
use crate::editor::compare::Compare;
use crate::editor::disk_edits::DiskEdits;
use crate::editor::disk_look::{DiskText, Look, Seen, Stamp, look};
use crate::editor::file_store::{CantOpen, CantSave, DiskFile};
use crate::editor::folders::SessionFolders;
use crate::editor::labels;
use crate::editor::open_files::{Conflict, FileKey, OpenFile};
use crate::editor::view::{EditorView, ROW_HEIGHT, Shown};
use crate::editor::who::Moment;
use crate::parts::banner::{Banner, Tone, banner};
use crate::parts::button::{ButtonKind, button};
use crate::theme::{TakoTheme, hsla};

const BETWEEN_TWO_LOOKS: Duration = Duration::from_secs(1);
const HEAD_BUTTON_PADDING: f32 = 4.;
const LINES_STAY_LIT: Duration = Duration::from_secs(1);

struct ToLook {
    disk: DiskFile,
    last: Option<Stamp>,
    folders: SessionFolders,
    now: Rope,
}

struct LitLines {
    lines: Vec<Range<usize>>,
}

impl LineDecorationProvider for LitLines {
    fn line_decorations(&self, rows: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let color = hsla(cx.palette().success_box);
        self.lines
            .iter()
            .flat_map(|lines| lines.start.max(rows.start)..lines.end.min(rows.end))
            .map(|row| LineDecoration::new(row).with_background(color))
            .collect()
    }
}

impl EditorView {
    pub(super) fn watch(&mut self, cx: &mut Context<EditorView>) {
        self.watching = Some(cx.spawn(async move |view, cx| {
            while let Ok(Some(looking)) = view.update(cx, |view, cx| view.look_at_shown_file(cx)) {
                looking.await;
                cx.background_executor().timer(BETWEEN_TWO_LOOKS).await;
            }
        }));
    }

    fn look_at_shown_file(&self, cx: &mut Context<EditorView>) -> Option<Task<()>> {
        let file = self.shown_file()?;
        let (key, turn, window) = (file.key.clone(), file.turn.clone(), self.window);
        Some(cx.spawn(async move |view, cx| {
            let _turn = turn.lock().await;
            look_again(&view, &key, window, cx).await;
        }))
    }

    fn to_look(&self, key: &FileKey, cx: &App) -> Option<ToLook> {
        let file = self.files.get(key)?;
        Some(ToLook {
            disk: file.disk.clone(),
            last: file.looked_at,
            folders: file.folders.clone(),
            now: file.now(cx),
        })
    }

    fn saw(
        &mut self,
        key: &FileKey,
        look: Look,
        looked_with: &Rope,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.files.get_mut(key) else {
            return;
        };
        file.looked_at = look.stamp;
        match look.seen {
            Seen::NothingNew => {}
            Seen::Deleted if file.is_deleted() => {}
            Seen::Deleted => {
                file.conflict = Some(Conflict::Deleted);
                file.compare = None;
                file.save_error = None;
                cx.notify();
            }
            Seen::CantEdit(cant_open) => self.saw_no_text(key, cant_open, cx),
            Seen::Text(theirs) => self.saw_text(key, *theirs, looked_with, window, cx),
        }
    }

    fn saw_no_text(
        &mut self,
        key: &FileKey,
        cant_open: Box<CantOpen>,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.files.get_mut(key) else {
            return;
        };
        if file.is_unsaved() {
            file.conflict = Some(Conflict::NotText);
            file.compare = None;
            file.save_error = Some(CantSave::ChangedOnDisk);
        } else {
            self.files.remove(key);
            self.show_instead(key, Shown::CantOpen(cant_open));
        }
        cx.notify();
    }

    fn saw_text(
        &mut self,
        key: &FileKey,
        mut theirs: DiskText,
        looked_with: &Rope,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let at = self.moment(key, cx);
        let Some(file) = self.files.get_mut(key) else {
            return;
        };
        let now = file.now(cx);
        if theirs.disk.has_the_bytes_of(&file.disk) {
            if file.conflict.take().is_some() {
                file.compare = None;
                file.save_error = None;
                cx.notify();
            }
            return;
        }
        if now == theirs.text.as_str() {
            file.matches(theirs.disk, now.clone(), at, &now);
            return cx.notify();
        }
        if now != *looked_with {
            theirs.edits = DiskEdits::between(&now.to_string(), &theirs.text);
        }
        if file.is_unsaved() {
            file.now_conflicts_with(theirs, cx);
        } else {
            file.take(theirs, at, window, cx);
        }
        cx.notify();
    }

    pub(super) fn moment(&self, key: &FileKey, cx: &App) -> Moment {
        let sessions = self.connection.read(cx).live_sessions();
        Moment::now(sessions.session(&key.session))
    }

    pub fn who_changed(&self, file: &OpenFile, cx: &App) -> Option<ArmId> {
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(&file.key.session)?;
        file.matched_the_disk.who_changed_since(&file.disk, live)
    }

    pub fn compare(&mut self, cx: &mut Context<EditorView>) {
        if let Some(file) = self.shown_file_mut() {
            file.compare = file.compare_with_theirs(cx);
            cx.notify();
        }
    }

    fn back_to_your_text(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if let Some(file) = self.shown_file_mut() {
            file.compare = None;
            self.focus_the_text(window, cx);
            cx.notify();
        }
    }

    fn keep_mine(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file() else {
            return;
        };
        if let Some(theirs) = file.theirs() {
            let (key, over) = (file.key.clone(), theirs.disk.clone());
            self.write(&key, Some(over), cx).detach();
            self.focus_the_text(window, cx);
        }
    }

    fn take_theirs(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(key) = self.shown_file().map(|file| file.key.clone()) else {
            return;
        };
        let at = self.moment(&key, cx);
        let Some(file) = self.files.get_mut(&key) else {
            return;
        };
        if let Some(Conflict::Changed(mut theirs)) = file.conflict.take() {
            theirs.edits = DiskEdits::between(&file.now(cx).to_string(), &theirs.text);
            file.take(*theirs, at, window, cx);
            self.focus_the_text(window, cx);
            cx.notify();
        }
    }

    fn save_it_again(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if let Some(key) = self.shown_file().map(|file| file.key.clone()) {
            self.write(&key, None, cx).detach();
            self.focus_the_text(window, cx);
        }
    }

    fn close_the_deleted_file(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file() else {
            return;
        };
        if file.has_your_text() {
            return window.dispatch_action(Box::new(CloseWindow), cx);
        }
        let key = file.key.clone();
        self.discard(&[key]);
        self.close(cx);
    }

    pub(super) fn disk_banner(&self, file: &OpenFile, cx: &Context<EditorView>) -> Option<Div> {
        let shown = match file.conflict.as_ref()? {
            Conflict::Changed(_) => Banner {
                tone: Tone::Question,
                title: labels::changed_on_disk(self.who_changed(file, cx).as_ref()),
                detail: labels::YOU_HAVE_UNSAVED_TEXT.into(),
                ask_error: None,
            },
            Conflict::NotText => return None,
            Conflict::Deleted => Banner {
                tone: Tone::Question,
                title: labels::DELETED_ON_DISK.into(),
                detail: labels::THE_ONLY_COPY.into(),
                ask_error: None,
            },
        };
        let buttons = match file.conflict.as_ref()? {
            Conflict::Changed(_) => vec![
                answer(
                    "compare-texts",
                    labels::COMPARE,
                    ButtonKind::Primary,
                    |view, _, cx| view.compare(cx),
                    cx,
                ),
                keep_mine(cx),
                take_theirs(cx),
            ],
            Conflict::NotText => return None,
            Conflict::Deleted => {
                let close = answer(
                    "close-deleted",
                    labels::CLOSE,
                    ButtonKind::Secondary,
                    EditorView::close_the_deleted_file,
                    cx,
                );
                let save = answer(
                    "save-again",
                    labels::SAVE_IT_AGAIN,
                    ButtonKind::Primary,
                    EditorView::save_it_again,
                    cx,
                );
                let can_save = !file.is_read_only();
                [Some(close), can_save.then_some(save)]
                    .into_iter()
                    .flatten()
                    .collect()
            }
        };
        Some(banner(shown, buttons, cx).debug_selector(|| "disk-banner".to_string()))
    }

    pub(super) fn compare_buttons(cx: &Context<EditorView>) -> Vec<Stateful<Div>> {
        let back = answer(
            "back-to-your-text",
            labels::BACK,
            ButtonKind::Secondary,
            EditorView::back_to_your_text,
            cx,
        );
        [back, keep_mine(cx), take_theirs(cx)]
            .map(|button| button.py(px(HEAD_BUTTON_PADDING)))
            .into()
    }

    pub(super) fn on_disk(&self, file: &OpenFile, cx: &App) -> SharedString {
        labels::on_disk(self.who_changed(file, cx).as_ref())
    }
}

pub(super) async fn look_again(
    view: &WeakEntity<EditorView>,
    key: &FileKey,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) {
    let Ok(Some(to_look)) = view.read_with(cx, |view, cx| view.to_look(key, cx)) else {
        return;
    };
    let looked_with = to_look.now.clone();
    let looked = cx
        .background_spawn(async move {
            look(&to_look.disk, to_look.last, &to_look.folders, &to_look.now)
        })
        .await;
    window
        .update(cx, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.saw(key, looked, &looked_with, window, cx)
            })
            .ok()
        })
        .ok();
}

fn keep_mine(cx: &Context<EditorView>) -> Stateful<Div> {
    answer(
        "keep-mine",
        labels::KEEP_MINE,
        ButtonKind::Secondary,
        EditorView::keep_mine,
        cx,
    )
}

fn take_theirs(cx: &Context<EditorView>) -> Stateful<Div> {
    answer(
        "take-theirs",
        labels::TAKE_THEIRS,
        ButtonKind::Secondary,
        EditorView::take_theirs,
        cx,
    )
}

fn answer(
    id: &'static str,
    label: &'static str,
    kind: ButtonKind,
    on_click: impl Fn(&mut EditorView, &mut Window, &mut Context<EditorView>) + 'static,
    cx: &Context<EditorView>,
) -> Stateful<Div> {
    button(id, label, kind, cx)
        .debug_selector(|| id.to_string())
        .on_click(cx.listener(move |view, _, window, cx| on_click(view, window, cx)))
}

impl OpenFile {
    fn now_conflicts_with(&mut self, theirs: DiskText, cx: &mut Context<EditorView>) {
        let is_shown_already = self
            .theirs()
            .is_some_and(|shown| shown.disk.has_the_bytes_of(&theirs.disk));
        if is_shown_already {
            return;
        }
        self.conflict = Some(Conflict::Changed(Box::new(theirs)));
        self.save_error = None;
        if self.compare.is_some() {
            self.compare = self.compare_with_theirs(cx);
        }
    }

    fn compare_with_theirs(&self, cx: &mut Context<EditorView>) -> Option<Compare> {
        let theirs = &self.theirs()?.text;
        let yours = self.now(cx).to_string();
        Some(Compare::new(theirs, &yours, self.grammar(), cx))
    }

    fn take(
        &mut self,
        theirs: DiskText,
        at: Moment,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.put_in(&theirs, window, cx);
        self.light_up(&theirs.edits, cx);
        let now = self.now(cx);
        self.matches(theirs.disk, now.clone(), at, &now);
    }

    fn put_in(&self, theirs: &DiskText, window: &mut Window, cx: &mut Context<EditorView>) {
        let edits = &theirs.edits;
        let Some((old, new)) = edits.as_one_edit() else {
            return;
        };
        self.text.update(cx, |state, cx| {
            let carets = state.selections().into_iter().map(|(range, reversed)| {
                let (start, end) = (
                    edits.moved_offset(range.start),
                    edits.moved_offset(range.end),
                );
                (start..end.max(start), reversed)
            });
            let carets = carets.collect();
            let scrolled = state.scroll_y_f64();
            let top_row = (-scrolled / f64::from(ROW_HEIGHT)) as usize;
            let top_line = state.display_map().display_row_to_buffer_line(top_row);
            let old_row = state.display_map().buffer_line_to_display_row(top_line);
            state.set_selected_range(old, cx);
            state.replace(theirs.text[new].to_string(), window, cx);
            state.set_selections(carets, cx);
            let new_line = edits.moved_line(top_line);
            let new_row = state.display_map().buffer_line_to_display_row(new_line);
            let moved_down = new_row as f64 - old_row as f64;
            state.set_scroll_y_f64(scrolled - moved_down * f64::from(ROW_HEIGHT), cx);
        });
    }

    fn light_up(&mut self, edits: &DiskEdits, cx: &mut Context<EditorView>) {
        if let Some(lit) = self.lit_lines.take() {
            lit.dispose(cx);
        }
        let lines = LitLines {
            lines: edits.new_lines().collect(),
        };
        let lit = self.text.update(cx, |state, cx| {
            state.create_line_decorations_collection(Rc::new(lines), cx)
        });
        self.lit_lines = Some(lit.clone());
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(LINES_STAY_LIT).await;
            cx.update(|cx| lit.dispose(cx));
        })
        .detach();
    }
}
