use std::time::Duration;

use gpui::{Context, Task};

use crate::editor::language_server::status::ServerNote;
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::EditorView;

const SHOWS_FOR: Duration = Duration::from_secs(3);
const WAIT_BEFORE_IT_SAYS_SO: Duration = Duration::from_secs(1);

pub struct EditNote {
    pub file: FileKey,
    pub stays_at: Option<usize>,
    says: ServerNote,
    _goes_away: Option<Task<()>>,
}

impl EditorView {
    pub(in crate::editor::language_server) fn edit_note(
        &self,
        file: &OpenFile,
    ) -> Option<&ServerNote> {
        let note = self.language.edits.note.as_ref();
        note.filter(|note| note.file == file.key)
            .map(|note| &note.says)
    }

    pub(super) fn say_for_a_moment(
        &mut self,
        file: &FileKey,
        says: ServerNote,
        cx: &mut Context<EditorView>,
    ) {
        let goes_away = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SHOWS_FOR).await;
            view.update(cx, |view, cx| {
                view.language.edits.note = None;
                cx.notify();
            })
            .ok();
        });
        self.language.edits.note = Some(EditNote {
            file: file.clone(),
            stays_at: None,
            says,
            _goes_away: Some(goes_away),
        });
        cx.notify();
    }

    pub(super) fn say_so_when_slow(
        &self,
        file: &FileKey,
        says: ServerNote,
        cx: &mut Context<EditorView>,
    ) -> Task<()> {
        let file = file.clone();
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(WAIT_BEFORE_IT_SAYS_SO).await;
            view.update(cx, |view, cx| {
                view.language.edits.note = Some(EditNote {
                    file,
                    stays_at: None,
                    says,
                    _goes_away: None,
                });
                cx.notify();
            })
            .ok();
        })
    }

    pub(super) fn say_until_you_move(
        &mut self,
        file: &FileKey,
        says: ServerNote,
        cx: &mut Context<EditorView>,
    ) {
        let Some(shown) = self.shown_file().filter(|shown| shown.key == *file) else {
            return;
        };
        self.language.edits.note = Some(EditNote {
            file: file.clone(),
            stays_at: Some(shown.text.read(cx).cursor()),
            says,
            _goes_away: None,
        });
        cx.notify();
    }
}
