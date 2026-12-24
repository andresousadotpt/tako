use gpui::{App, Div, ParentElement, SharedString, Styled, div};
use tako_terminal::visible;

use crate::parts::file_header::{FileNote, file_note, header};
use crate::parts::unsaved_dot::unsaved_dot;
use crate::story_list::LineCounts;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const RENAMED: &str = "Renamed";
const NEW_FILE: &str = "New file";
const STAYS_UNSAVED: &str = "Stays unsaved";
const BECOMES: &str = "→";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditHeader {
    pub badge: String,
    pub old_path: Option<SharedString>,
    pub path: SharedString,
    pub is_new: bool,
    pub stays_unsaved: bool,
    pub counts: Option<LineCounts>,
}

impl EditHeader {
    fn note(&self) -> Option<&'static str> {
        if self.old_path.is_some() {
            Some(RENAMED)
        } else {
            self.is_new.then_some(NEW_FILE)
        }
    }

    #[cfg(test)]
    pub fn text(&self) -> String {
        let old = self.old_path.iter().map(|old| format!("{old} {BECOMES} "));
        let notes = self.note().into_iter();
        let notes = notes.chain(self.stays_unsaved.then_some(STAYS_UNSAVED));
        let notes: String = notes.map(|note| format!("  {note}")).collect();
        format!("{}{}{notes}", old.collect::<String>(), self.path)
    }
}

pub fn edit_header(edited: &EditHeader, cx: &App) -> Div {
    let palette = cx.palette();
    let small = |text: &'static str| {
        div()
            .flex_none()
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(text)
    };
    let becomes = || {
        div()
            .flex_none()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(BECOMES)
    };
    let old = edited.old_path.iter();
    let old = old.flat_map(|old| [path_text(old, cx), becomes()]);
    let names = div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap_2()
        .children(old)
        .child(path_text(&edited.path, cx))
        .children(edited.note().map(small))
        .children(edited.stays_unsaved.then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .child(unsaved_dot("stays-unsaved", cx))
                .child(small(STAYS_UNSAVED))
        }));
    let counts = edited.counts.map(FileNote::Counts);
    header(&edited.badge, cx)
        .child(names)
        .children(counts.map(|counts| file_note(counts, cx)))
}

fn path_text(path: &str, cx: &App) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_ellipsis_start()
        .text_role(TextRole::Mono, cx)
        .text_color(hsla(cx.palette().text_soft))
        .child(visible(path))
}
