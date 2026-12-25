use gpui::{AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Styled, div, px};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::worktree::{LeftOut, Since, Watching, Worktree};

use crate::labels::plain_folder::{
    Clock, NO_CHANGES, as_it_was, doesnt_copy, names_and_why, since,
};
use crate::parts::empty_tab::empty_tab;
use crate::sessions::folder_name;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const BAR_HEIGHT: f32 = 44.;
const SPACE_AROUND_THE_NOTE: f32 = 10.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainFolder {
    name: String,
    since: Since,
    left_out: Vec<LeftOut>,
    more_left_out: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlainFolders {
    shown: Vec<PlainFolder>,
    is_next_to_others: bool,
}

impl PlainFolders {
    pub fn among<'a>(shown: impl IntoIterator<Item = &'a Worktree>) -> PlainFolders {
        let mut plain = PlainFolders::default();
        let mut places = 0;
        for worktree in shown {
            let is_only_shared = worktree.since.is_some() && worktree.arms.is_empty();
            if is_only_shared && worktree.files.is_empty() {
                continue;
            }
            places += 1;
            plain.shown.extend(PlainFolder::of(worktree));
        }
        plain.is_next_to_others = places > 1;
        plain
    }

    pub fn bars(&self, cx: &App) -> Vec<AnyElement> {
        let zone = TimeZone::system();
        let shown = self.shown.iter();
        shown
            .map(|folder| {
                let name = self.is_next_to_others.then_some(folder.name.as_str());
                div()
                    .flex_none()
                    .child(folder.bar(name, clock(&zone), cx))
                    .children(folder.note(cx))
                    .into_any_element()
            })
            .collect()
    }

    pub fn no_changes(&self, cx: &App) -> Option<AnyElement> {
        let [folder] = self.shown.as_slice() else {
            return None;
        };
        if self.is_next_to_others {
            return None;
        }
        let zone = TimeZone::system();
        let text = as_it_was(&folder.name, &folder.since, clock(&zone));
        let tab = empty_tab(NO_CHANGES, text, Vec::new(), cx)
            .debug_selector(|| "no-changes-in-your-folder".to_string());
        let shown = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(folder.note(cx))
            .child(tab);
        Some(shown.into_any_element())
    }
}

impl PlainFolder {
    fn of(worktree: &Worktree) -> Option<PlainFolder> {
        if worktree.watching == Watching::Gone {
            return None;
        }
        Some(PlainFolder {
            name: folder_name(&worktree.worktree),
            since: worktree.since.clone()?,
            left_out: worktree.left_out.clone(),
            more_left_out: worktree.more_left_out,
        })
    }

    fn bar(&self, name: Option<&str>, clock: Clock, cx: &App) -> Div {
        let selector = format!("since-{}", self.name);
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
    }

    fn note(&self, cx: &App) -> Option<Div> {
        if self.left_out.is_empty() {
            return None;
        }
        let selector = format!("left-out-{}", self.name);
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
