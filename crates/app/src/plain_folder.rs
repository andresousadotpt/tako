use std::path::{Path, PathBuf};

use gpui::{AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Styled, div, px};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::worktree::{LeftOut, Since, Watching, Worktree};

use crate::folder_undo::UndoControls;
use crate::labels::plain_folder::{
    Clock, NO_CHANGES, as_it_was, doesnt_copy, names_and_why, since,
};
use crate::labels::scratch::{THE_SCRATCH_FOLDER, THE_SCRATCH_FOLDER_AT_THE_START};
use crate::parts::empty_tab::empty_tab;
use crate::sessions::folder_name;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const BAR_HEIGHT: f32 = 44.;
const SPACE_AROUND_THE_NOTE: f32 = 10.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainFolder {
    folder: PathBuf,
    has_changes: bool,
    can_redo: bool,
    can_be_a_repo: bool,
    name: FolderName,
    since: Since,
    left_out: Vec<LeftOut>,
    more_left_out: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FolderName {
    Yours(String),
    Scratch,
}

impl FolderName {
    fn of(folder: &Path, scratch: Option<&Path>) -> FolderName {
        if scratch == Some(folder) {
            FolderName::Scratch
        } else {
            FolderName::Yours(folder_name(folder))
        }
    }

    fn in_a_sentence(&self) -> &str {
        match self {
            FolderName::Yours(name) => name,
            FolderName::Scratch => THE_SCRATCH_FOLDER,
        }
    }

    fn at_the_start(&self) -> &str {
        match self {
            FolderName::Yours(name) => name,
            FolderName::Scratch => THE_SCRATCH_FOLDER_AT_THE_START,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlainFolders {
    shown: Vec<PlainFolder>,
    is_next_to_others: bool,
}

impl PlainFolders {
    pub fn among<'a>(
        shown: impl IntoIterator<Item = &'a Worktree>,
        scratch: Option<&Path>,
    ) -> PlainFolders {
        let mut plain = PlainFolders::default();
        let mut places = 0;
        for worktree in shown {
            let is_only_shared = worktree.since.is_some() && worktree.arms.is_empty();
            if is_only_shared && worktree.files.is_empty() && !worktree.can_redo {
                continue;
            }
            places += 1;
            plain.shown.extend(PlainFolder::of(worktree, scratch));
        }
        plain.is_next_to_others = places > 1;
        plain
    }

    pub fn has(&self, folder: &Path) -> bool {
        self.shown.iter().any(|shown| shown.folder == folder)
    }

    pub fn have_buttons(&self) -> bool {
        self.shown
            .iter()
            .any(|shown| shown.can_redo || shown.can_be_a_repo)
    }

    pub fn bars(&self, controls: &UndoControls, cx: &App) -> Vec<AnyElement> {
        let zone = TimeZone::system();
        let shown = self.shown.iter();
        shown
            .map(|folder| {
                let name = self
                    .is_next_to_others
                    .then_some(folder.name.in_a_sentence());
                div()
                    .flex_none()
                    .child(folder.bar(name, clock(&zone), controls, cx))
                    .children(folder.note(cx))
                    .children(controls.under_the_bar(&folder.folder, cx))
                    .into_any_element()
            })
            .collect()
    }

    pub fn notes(&self, cx: &App) -> Vec<AnyElement> {
        let notes = self.shown.iter().filter_map(|folder| folder.note(cx));
        notes.map(IntoElement::into_any_element).collect()
    }

    pub fn no_changes(&self, controls: &UndoControls, cx: &App) -> Option<AnyElement> {
        let [folder] = self.shown.as_slice() else {
            return None;
        };
        let never_had_an_example = folder.name == FolderName::Scratch && !folder.can_redo;
        if self.is_next_to_others || never_had_an_example {
            return None;
        }
        let zone = TimeZone::system();
        let text = as_it_was(folder.name.at_the_start(), &folder.since, clock(&zone));
        let redo = folder.can_redo.then(|| controls.redo(&folder.folder, cx));
        let buttons = redo.into_iter().chain(folder.make_it_a_repo(controls, cx));
        let tab = empty_tab(NO_CHANGES, text, buttons.collect(), cx)
            .debug_selector(|| "no-changes-in-your-folder".to_string());
        let shown = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(folder.note(cx))
            .children(controls.under_the_bar(&folder.folder, cx))
            .child(tab);
        Some(shown.into_any_element())
    }
}

impl PlainFolder {
    fn of(worktree: &Worktree, scratch: Option<&Path>) -> Option<PlainFolder> {
        if worktree.watching == Watching::Gone {
            return None;
        }
        Some(PlainFolder {
            folder: worktree.worktree.clone(),
            has_changes: !worktree.files.is_empty(),
            can_redo: worktree.can_redo,
            can_be_a_repo: worktree.can_be_a_repo,
            name: FolderName::of(&worktree.worktree, scratch),
            since: worktree.since.clone()?,
            left_out: worktree.left_out.clone(),
            more_left_out: worktree.more_left_out,
        })
    }

    fn make_it_a_repo(&self, controls: &UndoControls, cx: &App) -> Option<AnyElement> {
        self.can_be_a_repo
            .then(|| controls.make_it_a_repo(&self.folder, cx))
    }

    fn bar(&self, name: Option<&str>, clock: Clock, controls: &UndoControls, cx: &App) -> Div {
        let redo = self.can_redo.then(|| controls.redo(&self.folder, cx));
        let undo_all = self
            .has_changes
            .then(|| controls.undo_all(&self.folder, cx));
        let selector = format!("since-{}", self.name.in_a_sentence());
        let text = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(since(&self.since, name, clock));
        gray_text(cx)
            .debug_selector(move || selector)
            .flex()
            .items_center()
            .gap_2()
            .h(px(BAR_HEIGHT))
            .child(text)
            .children(redo)
            .children(undo_all)
            .children(self.make_it_a_repo(controls, cx))
    }

    fn note(&self, cx: &App) -> Option<Div> {
        if self.left_out.is_empty() {
            return None;
        }
        let selector = format!("left-out-{}", self.name.in_a_sentence());
        let note = gray_text(cx)
            .debug_selector(move || selector)
            .py(px(SPACE_AROUND_THE_NOTE))
            .child(doesnt_copy(&self.left_out, self.more_left_out))
            .child(div().child(names_and_why(&self.left_out, self.more_left_out)));
        Some(note)
    }
}

fn gray_text(cx: &App) -> Div {
    div()
        .px_4()
        .border_b_1()
        .border_color(hsla(cx.palette().border))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
}

fn clock(zone: &TimeZone) -> Clock<'_> {
    Clock {
        now: Timestamp::now(),
        zone,
    }
}
