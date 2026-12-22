use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px, size,
};
use gpui_component::v_virtual_list;

use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels;
use crate::parts::file_header::{self, file_row, repo_note};
use crate::parts::tabs::{tab, tab_bar};
use crate::story_list::{FilesRow, StoryList, TooManyFiles};
use crate::story_view::StoryView;
use crate::theme::{TakoTheme, hsla};

const FILES_PADDING: f32 = 4.;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Story,
    Files,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    NextToTheThread,
    InOneColumn,
}

pub struct SidePane {
    story: Entity<StoryView>,
    tab: Tab,
    place: Place,
    thread_is_open: bool,
    _subscription: Subscription,
}

impl SidePane {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<SidePane>) -> SidePane {
        let story = cx.new(|cx| StoryView::new(connection, cx));
        let subscription = cx.observe(&story, |_, _, cx| cx.notify());
        SidePane {
            story,
            tab: Tab::default(),
            place: Place::default(),
            thread_is_open: true,
            _subscription: subscription,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<SidePane>) {
        if self.story.read(cx).session() == session.as_ref() {
            return;
        }
        self.tab = Tab::default();
        self.thread_is_open = true;
        self.story.update(cx, |story, cx| story.show(session, cx));
    }

    pub fn story(&self) -> &Entity<StoryView> {
        &self.story
    }

    pub fn shown_counts(&self, cx: &App) -> Option<SharedString> {
        let counts = self.story.read(cx).list().line_counts()?;
        let shown = format!(
            "{} {}",
            labels::added_lines(counts.added),
            labels::removed_lines(counts.removed)
        );
        Some(shown.into())
    }

    pub fn shown_file_count(&self, cx: &App) -> Option<SharedString> {
        let files = self.story.read(cx).list().file_count();
        (files > 0).then(|| labels::thousands(files).into())
    }

    pub fn has_something_to_show(&self, cx: &App) -> bool {
        !self.story.read(cx).list().is_empty()
    }

    pub fn put(&mut self, place: Place) {
        self.place = place;
    }

    pub fn shows_the_thread(&self) -> bool {
        self.place == Place::InOneColumn && self.thread_is_open
    }

    pub fn open_thread(&mut self, cx: &mut Context<SidePane>) {
        self.thread_is_open = true;
        cx.notify();
    }

    pub fn pick(&mut self, tab: Tab, cx: &mut Context<SidePane>) {
        self.tab = tab;
        if self.place == Place::InOneColumn {
            self.thread_is_open = false;
        }
        cx.notify();
    }

    fn go_to_file(&mut self, place: usize, cx: &mut Context<SidePane>) {
        self.story.update(cx, |story, cx| {
            if let Some(file) = story.list().file_at(place).cloned() {
                story.scroll_to(&file.worktree, &file.changed.path, None, cx);
            }
        });
        self.pick(Tab::Story, cx);
    }

    fn tabs(&self, cx: &Context<SidePane>) -> impl IntoElement {
        let open_tab = (!self.shows_the_thread()).then_some(self.tab);
        let thread = (self.place == Place::InOneColumn).then(|| {
            tab("thread-tab", labels::THREAD, None, open_tab.is_none(), cx)
                .on_click(cx.listener(|pane, _, _, cx| pane.open_thread(cx)))
        });
        let story = tab(
            "diff-tab",
            labels::DIFF,
            self.shown_counts(cx),
            open_tab == Some(Tab::Story),
            cx,
        );
        let files = tab(
            "files-tab",
            labels::FILES,
            self.shown_file_count(cx),
            open_tab == Some(Tab::Files),
            cx,
        );
        tab_bar(cx)
            .children(thread)
            .child(story.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Story, cx))))
            .child(files.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Files, cx))))
    }

    fn files(&self, cx: &Context<SidePane>) -> impl IntoElement {
        let list = self.story.read(cx).list();
        let sizes = (0..list.rows().len())
            .map(|row| size(px(0.), px(row_height(list, row))))
            .collect();
        v_virtual_list(
            cx.entity(),
            "files",
            Rc::new(sizes),
            |pane, rows: Range<usize>, _, cx| rows.map(|row| pane.files_row(row, cx)).collect(),
        )
        .flex_1()
        .min_h_0()
    }

    fn files_row(&self, row: usize, cx: &Context<SidePane>) -> AnyElement {
        let list = self.story.read(cx).list();
        let content = match list.rows().get(row) {
            Some(FilesRow::TooMany(files)) => return too_many_files(files, cx),
            Some(FilesRow::File(place)) => self.file(*place, cx),
            None => None,
        };
        let padding = space_above(list, row);
        div()
            .w_full()
            .px_2()
            .pt(px(padding))
            .children(content)
            .into_any_element()
    }

    fn file(&self, place: usize, cx: &Context<SidePane>) -> Option<AnyElement> {
        let story = self.story.read(cx);
        let file = story.list().file_at(place)?;
        let selector = format!("file-row-{}", file.key);
        let path = file.changed.path.clone().into();
        let row = file_row(&file.repo.0, path, story.note(file), cx)
            .id(file.key.clone())
            .debug_selector(move || selector)
            .on_click(cx.listener(move |pane, _, _, cx| pane.go_to_file(place, cx)));
        Some(row.into_any_element())
    }
}

fn row_height(list: &StoryList, row: usize) -> f32 {
    match list.rows()[row] {
        FilesRow::TooMany(_) => file_header::HEIGHT,
        FilesRow::File(_) => file_header::ROW_HEIGHT + space_above(list, row),
    }
}

fn space_above(list: &StoryList, row: usize) -> f32 {
    let row_above = row.checked_sub(1).map(|above| &list.rows()[above]);
    match row_above {
        Some(FilesRow::File(_)) => 0.,
        Some(FilesRow::TooMany(_)) | None => FILES_PADDING,
    }
}

fn too_many_files(files: &TooManyFiles, cx: &App) -> AnyElement {
    let selector = format!("too-many-{}", files.repo.0);
    let text = labels::too_many_files(files.changed, files.listed);
    repo_note(&files.repo.0, text.into(), cx)
        .debug_selector(move || selector)
        .border_b_1()
        .border_color(hsla(cx.palette().border))
        .into_any_element()
}

impl Render for SidePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SidePane>) -> impl IntoElement {
        let body = (!self.shows_the_thread()).then(|| match self.tab {
            Tab::Story => div()
                .flex_1()
                .min_h_0()
                .child(self.story.clone())
                .into_any_element(),
            Tab::Files => self.files(cx).into_any_element(),
        });
        div()
            .debug_selector(|| "side-pane".to_string())
            .flex()
            .flex_col()
            .size_full()
            .child(self.tabs(cx))
            .children(body)
    }
}
