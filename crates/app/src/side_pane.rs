mod evidence;
pub mod map;
mod scratch_files;

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EventEmitter,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px, size,
};
use gpui_component::v_virtual_list;
use jiff::Timestamp;
use jiff::tz::TimeZone;

use tako_app::terminal::TerminalKey;
use tako_protocol::agent::Agent;
use tako_protocol::arm::ArmId;
use tako_protocol::pull_request::PullRequests;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::session::SessionInfo;
use tako_protocol::task::{Pin, Plan, PlanState, RunStageState};
use tako_protocol::types::SessionId;
use tako_terminal::visible;

use self::map::MapTab;
use crate::activity::ActivityList;
use crate::connection::Connection;
use crate::guess_card::cover::cover;
use crate::labels;
use crate::labels::scratch::{EXAMPLES_SHOW_HERE, name_in_a_sentence};
use crate::loop_panel;
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::parts::covered::covered_code;
use crate::parts::empty_tab::empty_tab;
use crate::parts::file_header::{self, file_row, repo_note};
use crate::parts::tabs::{tab, tab_bar};
use crate::pull_request_story::PullRequestStory;
use crate::pull_requests::tab as pull_request_rows;
use crate::pull_requests::tab_view::pull_requests_tab;
use crate::story_list::{FilesRow, StoryList, TooManyFiles};
use crate::story_view::StoryView;
use crate::task_controls::TaskControls;
use crate::terminal_tab::TerminalTab;
use crate::unlisted_changes::{older_changes_band, unlisted_changes};

const FILES_PADDING: f32 = 4.;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Story,
    Loop,
    Evidence,
    Map,
    Terminal,
    Files,
    PullRequests,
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
    pull_request_story: Entity<PullRequestStory>,
    terminal: Entity<TerminalTab>,
    activity: Entity<ActivityList>,
    tab: Tab,
    place: Place,
    thread_is_open: bool,
    is_covered: bool,
    plan_waited: bool,
    showed_evidence: bool,
    map: MapTab,
    agents: Vec<Agent>,
    task_controls: TaskControls,
    _subscriptions: [Subscription; 4],
}

pub struct SaveAsAFolder(pub SessionId);

pub struct PeekAnyway;

impl EventEmitter<PeekAnyway> for SidePane {}

impl EventEmitter<SaveAsAFolder> for SidePane {}

impl SidePane {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<SidePane>) -> SidePane {
        let story = cx.new(|cx| StoryView::new(connection.clone(), cx));
        let pull_request_story = cx.new(|cx| PullRequestStory::new(connection.clone(), cx));
        let terminal = cx.new(|cx| TerminalTab::new(connection.clone(), cx));
        let activity = cx.new(|cx| ActivityList::new(connection.clone(), cx));
        let subscriptions = [
            cx.observe(&activity, |_, _, cx| cx.notify()),
            cx.observe(&story, |_, _, cx| cx.notify()),
            cx.observe(&pull_request_story, |_, _, cx| cx.notify()),
            cx.observe(&terminal, |pane, _, cx| {
                pane.follow_the_plan(cx);
                cx.notify();
            }),
        ];
        SidePane {
            connection,
            story,
            pull_request_story,
            terminal,
            activity,
            tab: Tab::default(),
            place: Place::default(),
            thread_is_open: true,
            is_covered: false,
            plan_waited: false,
            showed_evidence: false,
            map: MapTab::default(),
            agents: Vec::new(),
            task_controls: TaskControls::default(),
            _subscriptions: subscriptions,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<SidePane>) {
        if self.story.read(cx).session() == session.as_ref() {
            return;
        }
        self.tab = Tab::default();
        self.thread_is_open = true;
        self.plan_waited = false;
        self.showed_evidence = false;
        self.map = MapTab::default();
        self.story
            .update(cx, |story, cx| story.show(session.clone(), cx));
        self.pull_request_story
            .update(cx, |story, cx| story.show(session.clone(), cx));
        self.activity
            .update(cx, |list, cx| list.show(session.clone(), cx));
        self.terminal
            .update(cx, |terminal, cx| terminal.show_session(session, cx));
        self.follow_the_plan(cx);
        self.tell_the_terminal(cx);
    }

    pub fn set_agents(&mut self, agents: Vec<Agent>, cx: &mut Context<SidePane>) {
        self.agents = agents.clone();
        self.activity
            .update(cx, |list, cx| list.set_agents(agents, cx));
        cx.notify();
    }

    pub fn activity(&self) -> &Entity<ActivityList> {
        &self.activity
    }

    pub fn show_the_activity(&mut self, cx: &mut Context<SidePane>) {
        self.show_tab(Tab::Story, cx);
        self.activity.update(cx, |list, cx| list.open(cx));
    }

    pub fn connect(&mut self, controls: TaskControls, cx: &mut Context<SidePane>) {
        self.task_controls = controls;
        cx.notify();
    }

    fn follow_the_plan(&mut self, cx: &mut Context<SidePane>) {
        let plan_waits = self.waiting_plan(cx).is_some();
        let just_started_to_wait = plan_waits && !self.plan_waited;
        let tab = self.tab;
        if just_started_to_wait || !self.shows_the_usual_tabs(cx) {
            self.tab = Tab::Loop;
        } else if !plan_waits && self.tab == Tab::Loop {
            self.tab = Tab::default();
            self.thread_is_open = true;
        }
        self.plan_waited = plan_waits;
        self.follow_the_evidence(cx);
        self.follow_the_map(cx);
        if self.tab != tab {
            self.tell_the_terminal(cx);
        }
    }

    fn waiting_plan<'a>(&self, cx: &'a App) -> Option<&'a Plan> {
        let plan = self.info(cx)?.task.as_ref()?.plan.as_ref()?;
        (plan.state == PlanState::Waiting).then_some(plan)
    }

    fn stages_that_started(&self, cx: &App) -> Vec<String> {
        let task = self.info(cx).and_then(|info| info.task.as_ref());
        let stages = task
            .and_then(|task| task.run.as_ref())
            .map(|run| run.stages.as_slice())
            .unwrap_or_default();
        stages
            .iter()
            .filter(|stage| stage.state != RunStageState::Next)
            .map(|stage| stage.name.clone())
            .collect()
    }

    fn shows_the_usual_tabs(&self, cx: &App) -> bool {
        self.waiting_plan(cx).is_none() || self.terminal.read(cx).has_something_to_show(cx)
    }

    pub fn story(&self) -> &Entity<StoryView> {
        &self.story
    }

    pub fn pull_request_story(&self) -> &Entity<PullRequestStory> {
        &self.pull_request_story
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
        if counts.removed == 0 && self.has_only_a_scratch_folder(cx) {
            return Some(labels::added_lines(counts.added).into());
        }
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
            self.activity.update(cx, |list, cx| {
                list.start_folded(place == Place::InOneColumn, cx)
            });
            self.tell_the_terminal(cx);
        }
    }

    pub fn cover(&mut self, is_covered: bool, cx: &mut Context<SidePane>) {
        if self.is_covered != is_covered {
            self.is_covered = is_covered;
            self.tell_the_terminal(cx);
        }
    }

    pub fn is_in_one_column(&self) -> bool {
        self.place == Place::InOneColumn
    }

    pub fn shows_the_thread(&self) -> bool {
        self.is_in_one_column() && self.thread_is_open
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
        let shows_the_diff = !self.is_covered && self.shows_the_usual_tabs(cx);
        shows_the_diff && list.file_in(&pin.repo, &pin.path, arm).is_some()
    }

    pub fn show_pin(&mut self, pin: &Pin, arm: &ArmId, cx: &mut Context<SidePane>) {
        self.story
            .update(cx, |story, cx| story.scroll_to_pin(pin, arm, cx));
        self.pick(Tab::Story, cx);
    }

    pub fn show_your_part(&mut self, cx: &mut Context<SidePane>) {
        self.story
            .update(cx, |story, cx| story.scroll_to_your_part(cx));
        self.pick(Tab::Story, cx);
    }

    pub fn show_file_once_listed(
        &mut self,
        worktree: PathBuf,
        path: String,
        cx: &mut Context<SidePane>,
    ) {
        self.story.update(cx, |story, cx| {
            story.go_to_file_once_listed(worktree, path, cx)
        });
        self.pick(Tab::Story, cx);
    }

    pub fn show_changes_in(&mut self, worktree: &Path, cx: &mut Context<SidePane>) {
        if let Some(path) = self.first_change_in(worktree, cx) {
            self.story
                .update(cx, |story, cx| story.scroll_to(worktree, &path, None, cx));
        }
        self.pick(Tab::Story, cx);
    }

    fn first_change_in(&self, worktree: &Path, cx: &App) -> Option<String> {
        let list = self.story.read(cx).list();
        let mut files = list.files().filter_map(|(key, _)| list.file(key));
        let first = files.find(|file| file.worktree == worktree)?;
        Some(first.changed.path.clone())
    }

    fn go_to_file(&mut self, place: usize, cx: &mut Context<SidePane>) {
        self.story.update(cx, |story, cx| {
            if let Some(file) = story.list().file_at(place).cloned() {
                story.scroll_to(&file.worktree, &file.changed.path, None, cx);
            }
        });
        self.pick(Tab::Story, cx);
    }

    fn tabs(&self, cx: &Context<SidePane>) -> Div {
        let open_tab = (!self.shows_the_thread()).then_some(self.tab);
        let thread = (self.place == Place::InOneColumn).then(|| {
            tab("thread-tab", labels::THREAD, None, open_tab.is_none(), cx)
                .on_click(cx.listener(|pane, _, _, cx| pane.open_thread(cx)))
        });
        let the_loop = self.waiting_plan(cx).is_some().then(|| {
            let is_open = open_tab == Some(Tab::Loop);
            tab("loop-tab", labels::task::THE_LOOP, None, is_open, cx)
                .on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Loop, cx)))
        });
        let bar = tab_bar(cx).children(thread).children(the_loop);
        if !self.shows_the_usual_tabs(cx) {
            return bar;
        }
        let bar = bar
            .children(self.map_tab(open_tab, cx))
            .children(self.evidence_tab(open_tab, cx));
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
        let count = self
            .pull_requests(cx)
            .map(|known| known.pull_requests.len());
        let pull_requests = count.filter(|count| *count > 0).map(|count| {
            tab(
                "pull-requests-tab",
                labels::PULL_REQUESTS,
                Some(count.to_string().into()),
                open_tab == Some(Tab::PullRequests),
                cx,
            )
        });
        bar.child(story.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Story, cx))))
            .child(terminal.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Terminal, cx))))
            .child(files.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Files, cx))))
            .children(pull_requests.map(|tab| {
                tab.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::PullRequests, cx)))
            }))
    }

    fn info<'a>(&self, cx: &'a App) -> Option<&'a SessionInfo> {
        let session = self.story.read(cx).session()?;
        let live = self.connection.read(cx).live_sessions().session(session)?;
        Some(live.info())
    }

    fn has_only_a_scratch_folder(&self, cx: &App) -> bool {
        self.info(cx)
            .is_some_and(SessionInfo::has_only_a_scratch_folder)
    }

    fn pull_requests<'a>(&self, cx: &'a App) -> Option<&'a PullRequests> {
        let session = self.story.read(cx).session()?;
        self.connection.read(cx).push_flow(session)?.latest()
    }

    fn body(&self, window: &mut Window, cx: &mut Context<SidePane>) -> AnyElement {
        match self.tab {
            Tab::Loop => self.loop_panel(window, cx),
            Tab::Evidence => self.evidence(cx),
            Tab::Map => self.the_map(cx),
            Tab::Terminal => filling(self.terminal.clone()),
            Tab::Story | Tab::Files => self.changed_files(cx),
            Tab::PullRequests => {
                let known = self.pull_requests(cx);
                let rows = known
                    .map(|known| {
                        pull_request_rows::rows(known, Timestamp::now(), &TimeZone::system())
                    })
                    .unwrap_or_default();
                pull_requests_tab(rows, cx)
            }
        }
    }

    fn loop_panel(&self, window: &mut Window, cx: &mut Context<SidePane>) -> AnyElement {
        let Some(plan) = self.waiting_plan(cx).cloned() else {
            return div().into_any_element();
        };
        let started = self.stages_that_started(cx);
        let controls = &self.task_controls;
        filling(loop_panel::render(
            &plan,
            &started,
            &self.agents,
            controls,
            window,
            cx,
        ))
    }

    fn changed_files(&self, cx: &mut Context<SidePane>) -> AnyElement {
        let stopped = self
            .pull_request_story
            .update(cx, |story, cx| story.instead_of_the_story(cx));
        if let Some(stopped) = stopped {
            return stopped;
        }
        if let Some(unlisted) = unlisted_changes(&self.story, self.info(cx), cx) {
            return unlisted;
        }
        self.until_you_guess(cx).unwrap_or_else(|| self.changes(cx))
    }

    fn until_you_guess(&self, cx: &Context<SidePane>) -> Option<AnyElement> {
        self.info(cx)?.task.as_ref()?.guess_to_wait_for()?;
        let files = self.story.read(cx).list().file_count();
        let peek = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PeekAnyway));
        (files > 0).then(|| {
            let how_much = labels::guess::files_changed(files);
            cover(how_much, covered_code(cx), peek, cx).into_any_element()
        })
    }

    fn changes(&self, cx: &Context<SidePane>) -> AnyElement {
        let has_no_changes = self.story.read(cx).has_no_changes();
        let shows_files = self.tab == Tab::Files;
        match (shows_files, has_no_changes) {
            (false, true) => self.no_changes(cx),
            (true, true) if self.has_only_a_scratch_folder(cx) => self.no_scratch_files(cx),
            (true, true) => {
                let own = self.info(cx).map(SessionInfo::repo_or_folder);
                no_changed_files(own.unwrap_or_default(), cx)
            }
            (false, false) => self.diff(cx),
            (true, false) if self.has_only_a_scratch_folder(cx) => {
                let files = self.files(scratch_files::row_height, SidePane::scratch_files_row, cx);
                self.under_the_scratch_bar(files, cx)
            }
            (true, false) => self
                .files(row_height, SidePane::files_row, cx)
                .into_any_element(),
        }
    }

    fn diff(&self, cx: &App) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(self.folder_bars(cx))
            .child(filling(self.story.clone()))
            .into_any_element()
    }

    fn folder_bars(&self, cx: &App) -> Vec<AnyElement> {
        let story = self.story.read(cx);
        let controls = story.undo_controls(self.story.downgrade(), cx);
        story.plain_folders().bars(&controls, cx)
    }

    fn repo_card(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let story = self.story.read(cx);
        let controls = story.undo_controls(self.story.downgrade(), cx);
        controls.repo_card(window, cx)
    }

    fn no_changes(&self, cx: &Context<SidePane>) -> AnyElement {
        let story = self.story.read(cx);
        let controls = story.undo_controls(self.story.downgrade(), cx);
        if let Some(as_it_was) = story.plain_folders().no_changes(&controls, cx) {
            return as_it_was;
        }
        let has_only_scratch = self.has_only_a_scratch_folder(cx);
        let bars = if story.plain_folders().have_buttons() {
            Some(story.plain_folders().bars(&controls, cx))
        } else {
            has_only_scratch.then(|| story.plain_folders().notes(cx))
        };
        let info = self.info(cx);
        let has_arms = info.is_some_and(|info| !info.arms.is_empty());
        let text = if has_only_scratch {
            EXAMPLES_SHOW_HERE
        } else if has_arms {
            labels::NO_CHANGES_MEANS
        } else {
            labels::NO_ARMS_MEANS
        };
        let first_folder = info.and_then(|info| info.folders.first());
        let new_terminal = first_folder.map(|folder| new_terminal(folder.clone(), info, cx));
        let buttons = new_terminal.into_iter().collect();
        let tab = empty_tab(labels::NO_CHANGES, text, buttons, cx)
            .debug_selector(|| "no-changes".to_string());
        match bars {
            Some(bars) => {
                let column = div().flex().flex_col().flex_1().min_h_0();
                column.children(bars).child(tab).into_any_element()
            }
            None => tab.into_any_element(),
        }
    }

    pub fn open_terminal(&mut self, folder: PathBuf, cx: &mut Context<SidePane>) {
        self.show_tab(Tab::Terminal, cx);
        self.terminal
            .update(cx, |terminal, cx| terminal.open(folder, cx));
    }

    pub fn show_terminal(&mut self, key: TerminalKey, cx: &mut Context<SidePane>) {
        self.show_tab(Tab::Terminal, cx);
        self.terminal
            .update(cx, |terminal, cx| terminal.show(key, cx));
    }

    fn files(
        &self,
        height: fn(&StoryList, usize) -> f32,
        row_at: fn(&SidePane, usize, &Context<SidePane>) -> AnyElement,
        cx: &Context<SidePane>,
    ) -> impl IntoElement + use<> {
        let list = self.story.read(cx).list();
        let sizes = (0..list.rows().len())
            .map(|row| size(px(0.), px(height(list, row))))
            .collect();
        v_virtual_list(
            cx.entity(),
            "files",
            Rc::new(sizes),
            move |pane, rows: Range<usize>, _, cx| rows.map(|row| row_at(pane, row, cx)).collect(),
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
            .button_named(visible(&file.changed.path))
            .debug_selector(move || selector)
            .on_click(cx.listener(move |pane, _, _, cx| pane.go_to_file(place, cx)));
        Some(row.into_any_element())
    }
}

fn filling(view: impl IntoElement) -> AnyElement {
    div().flex_1().min_h_0().child(view).into_any_element()
}

fn new_terminal(folder: PathBuf, info: Option<&SessionInfo>, cx: &Context<SidePane>) -> AnyElement {
    let label = labels::new_terminal_in(&name_in_a_sentence(&folder, info));
    button("new-terminal-from-diff", label, ButtonKind::Secondary, cx)
        .debug_selector(|| "new-terminal-from-diff".to_string())
        .on_click(cx.listener(move |pane, _, _, cx| pane.open_terminal(folder.clone(), cx)))
        .into_any_element()
}

fn no_changed_files(own: RepoOrFolder, cx: &App) -> AnyElement {
    empty_tab(
        labels::NO_CHANGED_FILES,
        labels::no_changed_files_means(own),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<SidePane>) -> impl IntoElement {
        self.story.update(cx, |story, cx| {
            story.focus_the_undo_question(window, cx);
            story.focus_the_repo_card(window, cx);
        });
        let body = (!self.shows_the_thread()).then(|| self.body(window, cx));
        let shows_changes = !self.shows_the_thread() && matches!(self.tab, Tab::Story | Tab::Files);
        let shows_a_bar = self.place == Place::InOneColumn || self.shows_the_usual_tabs(cx);
        let older = shows_changes
            .then(|| older_changes_band(&self.story, self.info(cx), cx))
            .flatten();
        let shows_the_story = !self.shows_the_thread() && self.tab == Tab::Story;
        let their_head = shows_the_story
            .then(|| {
                self.pull_request_story
                    .update(cx, |story, cx| story.head(cx))
            })
            .flatten();
        div()
            .debug_selector(|| "side-pane".to_string())
            .flex()
            .flex_col()
            .size_full()
            .children(shows_a_bar.then(|| self.tabs(cx)))
            .children(their_head)
            .children(older)
            .children(body)
            .children(self.repo_card(window, cx))
            .children(shows_the_story.then(|| self.activity.clone()))
    }
}
