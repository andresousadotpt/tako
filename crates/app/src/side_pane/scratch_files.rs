use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::worktree::FileStatus;

use super::{SaveAsAFolder, SidePane, too_many_files};
use crate::folder_undo::view::{under_a_bar, waits};
use crate::labels;
use crate::labels::save_as_folder::SAVE_AS_A_FOLDER;
use crate::labels::scratch::{EXAMPLES_SHOW_HERE, IN_THE_SCRATCH_FOLDER, new_file};
use crate::labels::undo::CLOSE;
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::parts::empty_tab::empty_tab;
use crate::parts::error_line::error_box;
use crate::parts::file_header::{self, FileNote, file_note, path_text};
use crate::story_list::{FilesRow, StoryFile, StoryList};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SAVE_BUTTON: &str = "save-as-a-folder";
const BAR_HEIGHT: f32 = 44.;
const ROW_HEIGHT: f32 = 30.;

fn bar(button: AnyElement, cx: &App) -> Div {
    div()
        .debug_selector(|| "in-the-scratch-folder".to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(BAR_HEIGHT))
        .px_4()
        .border_b_1()
        .border_color(hsla(cx.palette().border))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(IN_THE_SCRATCH_FOLDER),
        )
        .child(button)
}

pub fn row_height(list: &StoryList, row: usize) -> f32 {
    match list.rows()[row] {
        FilesRow::TooMany(_) => file_header::HEIGHT,
        FilesRow::File(_) => ROW_HEIGHT,
    }
}

impl SidePane {
    pub(super) fn no_scratch_files(&self, cx: &Context<SidePane>) -> AnyElement {
        let tab = empty_tab(labels::NO_CHANGED_FILES, EXAMPLES_SHOW_HERE, Vec::new(), cx)
            .debug_selector(|| "no-changed-files".to_string());
        self.under_the_scratch_bar(tab, cx)
    }

    pub(super) fn under_the_scratch_bar(
        &self,
        content: impl IntoElement,
        cx: &Context<SidePane>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(bar(self.save_as_a_folder(cx), cx))
            .children(self.why_it_isnt_saved(cx))
            .child(content)
            .into_any_element()
    }

    fn save_as_a_folder(&self, cx: &Context<SidePane>) -> AnyElement {
        let session = self.story.read(cx).session();
        let connection = self.connection.read(cx);
        let free = session.filter(|session| connection.can_save_as_a_folder(session));
        let Some(session) = free.cloned() else {
            return waits(SAVE_BUTTON, SAVE_AS_A_FOLDER, cx);
        };
        button(SAVE_BUTTON, SAVE_AS_A_FOLDER, ButtonKind::Secondary, cx)
            .debug_selector(|| SAVE_BUTTON.to_string())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SaveAsAFolder(session.clone()))))
            .into_any_element()
    }

    fn why_it_isnt_saved(&self, cx: &Context<SidePane>) -> Option<AnyElement> {
        let session = self.story.read(cx).session()?.clone();
        let why = self.connection.read(cx).failed_folder_save(&session)?;
        let text = div()
            .debug_selector(|| "folder-not-saved".to_string())
            .child(why.to_string());
        let close = button("close-folder-not-saved", CLOSE, ButtonKind::Secondary, cx)
            .debug_selector(|| "close-folder-not-saved".to_string())
            .on_click(cx.listener(move |pane, _, _, cx| {
                pane.connection.update(cx, |connection, cx| {
                    connection.forget_the_failed_folder_save(&session, cx);
                });
            }));
        let shown = under_a_bar(cx).child(error_box(text, vec![close], cx));
        Some(shown.into_any_element())
    }

    pub(super) fn scratch_files_row(&self, row: usize, cx: &Context<SidePane>) -> AnyElement {
        let list = self.story.read(cx).list();
        match list.rows().get(row) {
            Some(FilesRow::TooMany(files)) => too_many_files(files, cx),
            Some(FilesRow::File(place)) => self.scratch_file(*place, cx),
            None => div().into_any_element(),
        }
    }

    fn scratch_file(&self, place: usize, cx: &Context<SidePane>) -> AnyElement {
        let story = self.story.read(cx);
        let Some(file) = story.list().file_at(place) else {
            return div().into_any_element();
        };
        let palette = cx.palette();
        let fill = hsla(palette.fill);
        let selector = format!("file-row-{}", file.key);
        let path: SharedString = file.changed.path.clone().into();
        div()
            .id(file.key.clone())
            .button_named(path.clone())
            .debug_selector(move || selector)
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_4()
            .border_b_1()
            .border_color(hsla(palette.border))
            .cursor_pointer()
            .hover(move |row| row.bg(fill))
            .child(path_text(path, cx).text_color(hsla(palette.text)))
            .children(note(file, story.note(file), cx))
            .on_click(cx.listener(move |pane, _, _, cx| pane.go_to_file(place, cx)))
            .into_any_element()
    }
}

fn note(file: &StoryFile, note: Option<FileNote>, cx: &App) -> Option<Div> {
    match (file.changed.status, note) {
        (_, Some(FileNote::WorkingOnIt(who))) => Some(file_note(FileNote::WorkingOnIt(who), cx)),
        (FileStatus::Added, _) => {
            let text = new_file(file.changed.added);
            Some(
                div()
                    .debug_selector(|| format!("new-file-{text}"))
                    .flex_none()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(text.clone()),
            )
        }
        (_, note) => note.map(|note| file_note(note, cx)),
    }
}
