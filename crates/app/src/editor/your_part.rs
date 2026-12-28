use std::path::Path;

use gpui::App;
use tako_protocol::blank::Blank;
use tako_protocol::session::SessionInfo;
use tako_protocol::task::Task;

use super::folders::Place;
use super::open_files::OpenFile;
use super::view::EditorView;
use crate::blank_card::place::lines_of_your_part;
use crate::labels::blank as labels;
use crate::parts::status_line::{StatusNote, StatusTone};

impl EditorView {
    pub(super) fn is_in_your_part(&self, file: &OpenFile, cx: &App) -> bool {
        let live = self.connection.read(cx).live_sessions();
        let place = file.disk.place.as_ref();
        let has_a_part_here = live
            .session(&file.key.session)
            .zip(place)
            .and_then(|(live, place)| your_part_in(live.info(), place));
        let Some(blank) = has_a_part_here else {
            return false;
        };
        let text = file.now(cx).to_string();
        let lines = text
            .split('\n')
            .enumerate()
            .map(|(at, line)| (at + 1, line));
        let caret = file.text.read(cx).cursor_position().line as usize + 1;
        lines_of_your_part(blank, lines).is_some_and(|part| part.contains(&caret))
    }

    pub(super) fn your_part_note(&self, file: &OpenFile, cx: &App) -> Option<StatusNote> {
        let text = match self.completion_is_off(cx) {
            true => labels::YOUR_BLANK,
            false => labels::YOUR_BLANK_AND_NAMES,
        };
        self.is_in_your_part(file, cx).then(|| StatusNote {
            tone: StatusTone::Working,
            ..StatusNote::plain(text)
        })
    }

    #[cfg(test)]
    pub fn your_part_text(&self, cx: &App) -> Option<String> {
        let note = self.your_part_note(self.shown_file()?, cx)?;
        Some(note.text.to_string())
    }
}

fn your_part_in<'a>(info: &'a SessionInfo, place: &Place) -> Option<&'a Blank> {
    let blank = info.task.as_ref().and_then(Task::open_blank)?;
    let arm = info.arms.iter().find(|arm| arm.arm == blank.by.arm)?;
    let is_here = arm.work_folder() == Some(place.folder.path.as_path())
        && place.path.as_path() == Path::new(&blank.path);
    is_here.then_some(blank)
}
