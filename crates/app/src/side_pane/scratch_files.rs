use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::worktree::FileStatus;

use super::{SidePane, too_many_files};
use crate::labels;
use crate::labels::scratch::{EXAMPLES_SHOW_HERE, IN_THE_SCRATCH_FOLDER, new_file};
use crate::parts::empty_tab::empty_tab;
use crate::parts::file_header::{self, FileNote, file_note, path_text};
use crate::story_list::{FilesRow, StoryFile, StoryList};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const BAR_HEIGHT: f32 = 44.;
const ROW_HEIGHT: f32 = 30.;

pub fn none(cx: &App) -> AnyElement {
    let tab = empty_tab(labels::NO_CHANGED_FILES, EXAMPLES_SHOW_HERE, Vec::new(), cx)
        .debug_selector(|| "no-changed-files".to_string());
    under_the_bar(tab, cx)
}

pub fn under_the_bar(content: impl IntoElement, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(bar(cx))
        .child(content)
        .into_any_element()
}

fn bar(cx: &App) -> Div {
    div()
        .debug_selector(|| "in-the-scratch-folder".to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(px(BAR_HEIGHT))
        .px_4()
        .border_b_1()
        .border_color(hsla(cx.palette().border))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(IN_THE_SCRATCH_FOLDER)
}

pub fn row_height(list: &StoryList, row: usize) -> f32 {
    match list.rows()[row] {
        FilesRow::TooMany(_) => file_header::HEIGHT,
        FilesRow::File(_) => ROW_HEIGHT,
    }
}

impl SidePane {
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
