use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px, size,
};
use gpui_component::v_virtual_list;

use tako_app::terminal::TerminalKey;
use tako_protocol::arm::ArmId;
use tako_protocol::session::SessionInfo;
use tako_protocol::task::Pin;
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::empty_tab::empty_tab;
use crate::parts::file_header::{self, file_row, repo_note};
use crate::parts::tabs::{tab, tab_bar};
use crate::sessions::folder_name;
use crate::story_list::{FilesRow, StoryList, TooManyFiles};
use crate::story_view::StoryView;
use crate::terminal_tab::TerminalTab;
use crate::unlisted_changes::{older_changes_band, unlisted_changes};

const FILES_PADDING: f32 = 4.;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Story,
    Terminal,
    Files,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    NextToTheThread,
    InOneColumn,
}

pub struct SidePane {
    connection: Entity<Connection>,
    story: Entity<StoryView>,
    terminal: Entity<TerminalTab>,
    tab: Tab,
    place: Place,
    thread_is_open: bool,
    is_covered: bool,
    shows_a_terminal_you_opened: bool,
    _subscriptions: [Subscription; 2],
}

impl SidePane {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<SidePane>) -> SidePane {
        let story = cx.new(|cx| StoryView::new(connection.clone(), cx));
        let terminal = cx.new(|cx| TerminalTab::new(connection.clone(), cx));
        let subscriptions = [
            cx.observe(&story, |_, _, cx| cx.notify()),
            cx.observe(&terminal, |_, _, cx| cx.notify()),
        ];
        SidePane {
            connection,
            story,
            terminal,
            tab: Tab::default(),
            place: Place::default(),
            thread_is_open: true,
            is_covered: false,
            shows_a_terminal_you_opened: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<SidePane>) {
        if self.story.read(cx).session() == session.as_ref() {
            return;
        }
        self.tab = Tab::default();
        self.thread_is_open = true;
        self.shows_a_terminal_you_opened = false;
        self.story
            .update(cx, |story, cx| story.show(session.clone(), cx));
        self.terminal
            .update(cx, |terminal, cx| terminal.show_session(session, cx));
        self.tell_the_terminal(cx);
    }

    pub fn story(&self) -> &Entity<StoryView> {
        &self.story
    }

    pub fn terminal(&self) -> &Entity<TerminalTab> {
        &self.terminal
    }

    fn tell_the_terminal(&self, cx: &mut Context<SidePane>) {
        let is_shown = self.tab == Tab::Terminal && !self.shows_the_thread() && !self.is_covered;
        self.terminal
            .update(cx, |terminal, cx| terminal.set_shown(is_shown, cx));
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

    pub fn put(&mut self, place: Place, cx: &mut Context<SidePane>) {
        if self.place != place {
            self.place = place;
            self.tell_the_terminal(cx);
        }
    }

    pub fn cover(&mut self, is_covered: bool, cx: &mut Context<SidePane>) {
        if self.is_covered != is_covered {
            self.is_covered = is_covered;
            self.tell_the_terminal(cx);
        }
    }

    pub fn shows_a_terminal_you_opened(&self) -> bool {
        self.shows_a_terminal_you_opened
    }

    pub fn forget_the_terminal_you_opened(&mut self) {
        self.shows_a_terminal_you_opened = false;
    }

    pub fn shows_the_thread(&self) -> bool {
        self.place == Place::InOneColumn && self.thread_is_open
    }

    pub fn open_thread(&mut self, cx: &mut Context<SidePane>) {
        self.thread_is_open = true;
        self.tell_the_terminal(cx);
        cx.notify();
    }

    pub fn pick(&mut self, tab: Tab, cx: &mut Context<SidePane>) {
        self.show_tab(tab, cx);
        if tab == Tab::Terminal {
            self.terminal.update(cx, TerminalTab::focus_terminal);
        }
    }

    fn show_tab(&mut self, tab: Tab, cx: &mut Context<SidePane>) {
        self.tab = tab;
        if self.place == Place::InOneColumn {
            self.thread_is_open = false;
        }
        self.tell_the_terminal(cx);
        cx.notify();
    }

    pub fn can_show(&self, pin: &Pin, arm: &ArmId, cx: &App) -> bool {
        let list = self.story.read(cx).list();
        !self.is_covered && list.file_in(&pin.repo, &pin.path, arm).is_some()
    }

    pub fn show_pin(&mut self, pin: &Pin, arm: &ArmId, cx: &mut Context<SidePane>) {
        self.story
            .update(cx, |story, cx| story.scroll_to_pin(pin, arm, cx));
        self.pick(Tab::Story, cx);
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
        let terminal = tab(
            "terminal-tab-button",
            labels::TERMINAL,
            None,
            open_tab == Some(Tab::Terminal),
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
            .child(terminal.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Terminal, cx))))
            .child(files.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Files, cx))))
    }

    fn info<'a>(&self, cx: &'a App) -> Option<&'a SessionInfo> {
        let session = self.story.read(cx).session()?;
        let live = self.connection.read(cx).live_sessions().session(session)?;
        Some(live.info())
    }

    fn body(&self, cx: &Context<SidePane>) -> AnyElement {
        if self.tab == Tab::Terminal {
            return filling(self.terminal.clone());
        }
        if let Some(unlisted) = unlisted_changes(&self.story, self.info(cx), cx) {
            return unlisted;
        }
        self.changes(cx)
    }

    fn changes(&self, cx: &Context<SidePane>) -> AnyElement {
        let has_no_changes = self.story.read(cx).has_no_changes();
        match self.tab {
            Tab::Story if has_no_changes => self.no_changes(cx),
            Tab::Files if has_no_changes => no_changed_files(cx),
            Tab::Story => filling(self.story.clone()),
            Tab::Terminal => filling(self.terminal.clone()),
            Tab::Files => self.files(cx).into_any_element(),
        }
    }

    fn no_changes(&self, cx: &Context<SidePane>) -> AnyElement {
        let info = self.info(cx);
        let has_arms = info.is_some_and(|info| !info.arms.is_empty());
        let text = if has_arms {
            labels::NO_CHANGES_MEANS
        } else {
            labels::NO_ARMS_MEANS
        };
        let first_folder = info.and_then(|info| info.folders.first());
        let new_terminal = first_folder.map(|folder| new_terminal(folder.clone(), cx));
        let buttons = new_terminal.into_iter().collect();
        empty_tab(labels::NO_CHANGES, text, buttons, cx)
            .debug_selector(|| "no-changes".to_string())
            .into_any_element()
    }

    pub fn open_terminal(&mut self, folder: PathBuf, cx: &mut Context<SidePane>) {
        self.shows_a_terminal_you_opened = true;
        self.show_tab(Tab::Terminal, cx);
        self.terminal
            .update(cx, |terminal, cx| terminal.open(folder, cx));
    }

    pub fn show_terminal(&mut self, key: TerminalKey, cx: &mut Context<SidePane>) {
        self.shows_a_terminal_you_opened = true;
        self.show_tab(Tab::Terminal, cx);
        self.terminal
            .update(cx, |terminal, cx| terminal.show(key, cx));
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

fn filling(view: impl IntoElement) -> AnyElement {
    div().flex_1().min_h_0().child(view).into_any_element()
}

fn new_terminal(folder: PathBuf, cx: &Context<SidePane>) -> AnyElement {
    let label = labels::new_terminal_in(&folder_name(&folder));
    button("new-terminal-from-diff", label, ButtonKind::Secondary, cx)
        .debug_selector(|| "new-terminal-from-diff".to_string())
        .on_click(cx.listener(move |pane, _, _, cx| pane.open_terminal(folder.clone(), cx)))
        .into_any_element()
}

fn no_changed_files(cx: &App) -> AnyElement {
    empty_tab(
        labels::NO_CHANGED_FILES,
        labels::NO_CHANGED_FILES_MEANS,
        Vec::new(),
        cx,
    )
    .debug_selector(|| "no-changed-files".to_string())
    .into_any_element()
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
        .into_any_element()
}

impl Render for SidePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SidePane>) -> impl IntoElement {
        let body = (!self.shows_the_thread()).then(|| self.body(cx));
        let shows_changes = !self.shows_the_thread() && self.tab != Tab::Terminal;
        let older = shows_changes
            .then(|| older_changes_band(&self.story, self.info(cx), cx))
            .flatten();
        div()
            .debug_selector(|| "side-pane".to_string())
            .flex()
            .flex_col()
            .size_full()
            .child(self.tabs(cx))
            .children(older)
            .children(body)
    }
}
