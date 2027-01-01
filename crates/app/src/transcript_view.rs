use std::env;
use std::path::{Path, PathBuf};

use agent_client_protocol_schema::v1::ToolCallLocation;
use gpui::{
    AnyElement, App, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, WeakEntity, div, px,
};
use gpui_base::SelectableText;
use gpui_component::{ActiveTheme, Icon};
use gpui_kit_assets::IconName;
use tako_app::live_sessions::{Ending, LiveSession};
use tako_app::transcript::{Entry, ToolContent, ToolEntry};
use tako_protocol::arm::{ArmId, FolderAddedUpdate, NewWorktreeUpdate, SavedAsAFolderUpdate};
use tako_protocol::types::SessionId;

use crate::arm_ending::{self, Details};
use crate::connection::Connection;
use crate::editor::folders::SessionFolders;
use crate::labels::save_as_folder::{THE_SCRATCH_FOLDER_IS_GONE, saved_in};
use crate::labels::{self, push, scratch};
use crate::learning_session::trace;
use crate::markdown::markdown;
use crate::parts::button::NamedButton;
use crate::parts::covered::covered_text;
use crate::parts::repo_badge::name_of_repo;
use crate::path_link::PathLinks;
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::tool_title::without_shown_paths;

pub const ROW_GAP: Pixels = px(18.);
const GAP_BETWEEN_TOOL_CALLS: Pixels = px(10.);
const GAP_BELOW_THE_ARMS: Pixels = px(10.);
const CHECK_SIZE: f32 = 12.;
const SPACE_AFTER_CHECK: f32 = 9.;
const GAP_ABOVE_WHO_WAITS: Pixels = px(14.);

fn endings_and_arms(live: &LiveSession, arm: &ArmId) -> Vec<Row> {
    let endings = live.endings(arm);
    let arms_come_first = endings.iter().any(arm_ending::is_not_trusted);
    let mut rows: Vec<Row> = endings.into_iter().map(Row::Ending).collect();
    if !live.info().arms.is_empty() {
        let place = if arms_come_first { 0 } else { rows.len() };
        rows.insert(place, Row::Arms);
    }
    rows
}

pub struct Rows {
    pub connection: Entity<Connection>,
    pub view: WeakEntity<SessionView>,
    pub session: SessionId,
    pub arm: ArmId,
}

enum Row {
    Entry(Entry),
    WaitsForTheLimit,
    Ending(Ending),
    Arms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hides {
    Nothing,
    UnderACover,
    WithNoTrace,
}

struct ArmOf {
    worktree: PathBuf,
    folders: SessionFolders,
}

impl Rows {
    pub fn render(&self, index: usize, cx: &mut App) -> AnyElement {
        let Some((row, arm)) = self.row(index, cx) else {
            return div().into_any_element();
        };
        let open = self
            .view
            .upgrade()
            .is_some_and(|view| view.read(cx).is_open(index));
        let hides = self.what_it_hides(index, cx);
        if hides != Hides::Nothing {
            match row {
                Row::Entry(Entry::Text(_)) if hides == Hides::WithNoTrace => {
                    return div().into_any_element();
                }
                Row::Entry(Entry::Text(_)) => {
                    let gap = self.gap_above(index, cx);
                    return div().pt(gap).child(covered_text(cx)).into_any_element();
                }
                Row::Entry(Entry::Thought(_) | Entry::Tool(_)) => {
                    return div().into_any_element();
                }
                _ => {}
            }
        }
        let element = match row {
            Row::Entry(Entry::You(text)) => you(("you", index), text, cx),
            Row::Entry(Entry::Text(text)) => arm_text(index, text, cx),
            Row::Entry(Entry::Thought(text)) => self.thought(index, text, open, cx),
            Row::Entry(Entry::Tool(tool)) => self.tool(index, &tool, &arm, open, cx),
            Row::Entry(Entry::Notice(text)) => notice(text, cx),
            Row::Entry(Entry::TurnEnded(reason)) => muted(labels::turn_ended(&reason), cx),
            Row::WaitsForTheLimit => self.waits_for_the_limit(cx),
            Row::Ending(ending) => {
                let details = Details { index, open };
                arm_ending::render(self, &ending, details, cx)
            }
            Row::Entry(Entry::NewWorktree(new)) => self.new_worktree(&new, cx),
            Row::Entry(Entry::WritesInYourFolder(writes)) => named_line(
                "writes-in-your-folder",
                labels::writes_in_your_folder(&writes),
                cx,
            ),
            Row::Entry(Entry::FolderAdded(added)) => folder_added(&added, cx),
            Row::Entry(Entry::SavedAsAFolder(saved)) => saved_as_a_folder(&saved, cx),
            Row::Entry(Entry::NewAgentSession) => arm_ending::new_agent_session(&self.arm, cx),
            Row::Arms => {
                let gap = self.gap_above(index, cx);
                return div().pt(gap).child(self.arms(cx)).into_any_element();
            }
        };
        div()
            .pt(self.gap_above(index, cx))
            .child(
                div()
                    .debug_selector(move || format!("entry-{index}"))
                    .child(element),
            )
            .into_any_element()
    }

    fn what_it_hides(&self, index: usize, cx: &App) -> Hides {
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(&self.session);
        let task = live.and_then(|live| live.info().task.as_ref());
        let Some(task) = task.filter(|task| task.hides(&self.arm)) else {
            return Hides::Nothing;
        };
        if !trace::asks(task) {
            return Hides::UnderACover;
        }
        let arm = live.and_then(|live| live.arm(&self.arm));
        let you_asked = arm.and_then(|arm| arm.transcript().first_answer_to_you());
        if you_asked.is_some_and(|asked| index >= asked) {
            Hides::Nothing
        } else {
            Hides::WithNoTrace
        }
    }

    fn new_worktree(&self, new: &NewWorktreeUpdate, cx: &App) -> AnyElement {
        let palette = cx.palette();
        let color = if new.is_newest {
            palette.muted
        } else {
            palette.soon
        };
        let repo = name_of_repo(&new.repo, cx);
        let text = push::goes_on_in(new, &repo, &self.arm);
        div()
            .debug_selector(|| "new-worktree".to_string())
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(color))
            .child(text)
            .into_any_element()
    }

    fn gap_above(&self, index: usize, cx: &App) -> Pixels {
        let Some(before) = index.checked_sub(1) else {
            return px(0.);
        };
        if self.is_tool_call(before, cx) && self.is_tool_call(index, cx) {
            GAP_BETWEEN_TOOL_CALLS
        } else if matches!(self.row(before, cx), Some((Row::Arms, _))) {
            GAP_BELOW_THE_ARMS
        } else {
            ROW_GAP
        }
    }

    fn is_tool_call(&self, index: usize, cx: &App) -> bool {
        let sessions = self.connection.read(cx).live_sessions();
        let arm = sessions
            .session(&self.session)
            .and_then(|live| live.arm(&self.arm));
        let entry = arm.and_then(|arm| arm.transcript().entries().get(index));
        matches!(entry, Some(Entry::Tool(_)))
    }

    fn row(&self, index: usize, cx: &App) -> Option<(Row, ArmOf)> {
        let connection = self.connection.read(cx);
        let sessions = connection.live_sessions();
        let live = sessions.session(&self.session)?;
        let arm_of = ArmOf {
            worktree: live
                .arm_info(&self.arm)
                .and_then(|info| info.work_folder())
                .unwrap_or(Path::new(""))
                .to_path_buf(),
            folders: SessionFolders::of(live.info()),
        };
        let arm = live.arm(&self.arm)?;
        let entries = arm.transcript().entries();
        if let Some(entry) = entries.get(index) {
            return Some((Row::Entry(entry.clone()), arm_of));
        }
        let waits = live
            .waits_for_the_limit(&self.arm)
            .then_some(Row::WaitsForTheLimit);
        let row = waits
            .into_iter()
            .chain(endings_and_arms(live, &self.arm))
            .nth(index - entries.len())?;
        Some((row, arm_of))
    }

    fn arms(&self, cx: &App) -> AnyElement {
        let chips = self
            .view
            .upgrade()
            .and_then(|view| view.read(cx).arms_row(self.view.clone(), cx));
        div()
            .flex()
            .flex_col()
            .gap(GAP_ABOVE_WHO_WAITS)
            .children(chips)
            .children(self.who_waits(cx))
            .into_any_element()
    }

    fn who_waits(&self, cx: &App) -> Option<AnyElement> {
        let sessions = self.connection.read(cx).live_sessions();
        let arms = &sessions.session(&self.session)?.info().arms;
        let (writer, waiting) = arms
            .iter()
            .find_map(|arm| Some((arm.waits_for.as_ref()?, &arm.arm)))?;
        let text = labels::would_change_the_same_files(writer, waiting);
        Some(named_line("who-waits", text, cx))
    }

    fn waits_for_the_limit(&self, cx: &App) -> AnyElement {
        let selector = waits_id(&self.arm);
        div()
            .debug_selector(move || selector)
            .flex()
            .justify_end()
            .child(muted(labels::WAITS_FOR_THE_LIMIT.to_string(), cx))
            .into_any_element()
    }

    fn thought(&self, index: usize, text: String, open: bool, cx: &App) -> AnyElement {
        let body = open.then(|| {
            div()
                .pl_4()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(text)
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.folding_line(index, open, labels::THOUGHT.to_string(), None, cx))
            .children(body)
            .into_any_element()
    }

    fn tool(
        &self,
        index: usize,
        tool: &ToolEntry,
        arm: &ArmOf,
        open: bool,
        cx: &App,
    ) -> AnyElement {
        let status = labels::tool_status(tool.status);
        let title = without_shown_paths(tool, &arm.worktree);
        let line = format!("{status} {title}");
        let links = PathLinks {
            view: &self.view,
            folders: &arm.folders,
            worktree: &arm.worktree,
            entry: index,
        };
        let details = (!tool.locations.is_empty()).then(|| locations(&links, &tool.locations, cx));
        let content = open.then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .pl_4()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(cx.palette().muted))
                .children(tool.content.iter().enumerate().map(|(place, content)| {
                    let place = tool.locations.len() + place;
                    tool_content(&links, place, content, cx)
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.folding_line(index, open, line, details, cx))
            .children(content)
            .into_any_element()
    }

    fn folding_line(
        &self,
        index: usize,
        open: bool,
        text: String,
        details: Option<AnyElement>,
        cx: &App,
    ) -> impl IntoElement {
        let view = self.view.clone();
        let arrow = if open { "▾" } else { "▸" };
        div()
            .id(ElementId::NamedInteger("fold".into(), index as u64))
            .button_named(text.clone())
            .debug_selector(move || format!("fold-{index}"))
            .flex()
            .gap_2()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                view.update(cx, |view, cx| view.toggle_entry(index, cx))
                    .ok();
            })
            .child(arrow)
            .child(text)
            .children(details)
    }
}

pub fn waits_id(arm: &ArmId) -> String {
    format!("waits-{arm}")
}

fn locations(links: &PathLinks, locations: &[ToolCallLocation], cx: &App) -> AnyElement {
    let last = locations.len().saturating_sub(1);
    let shown = locations.iter().enumerate().map(|(place, location)| {
        let text = labels::tool_location(location, links.worktree);
        div()
            .flex()
            .max_w_full()
            .min_w_0()
            .child(links.link(place, &location.path, location.line, text, cx))
            .children((place < last).then_some(","))
    });
    div()
        .flex()
        .flex_wrap()
        .min_w_0()
        .gap_x_1()
        .children(shown)
        .into_any_element()
}

fn tool_content(links: &PathLinks, place: usize, content: &ToolContent, cx: &App) -> AnyElement {
    match content {
        ToolContent::Text(text) => div().child(text.clone()).into_any_element(),
        ToolContent::Terminal(terminal) => {
            div().child(labels::terminal(terminal)).into_any_element()
        }
        ToolContent::Diff {
            path,
            added,
            removed,
        } => {
            let shown = labels::relative(path, links.worktree);
            div()
                .flex()
                .gap_2()
                .child(links.link(place, path, None, shown, cx))
                .child(labels::changed_lines(*added, *removed))
                .into_any_element()
        }
    }
}

pub fn you(id: impl Into<ElementId>, text: String, cx: &App) -> AnyElement {
    div()
        .flex()
        .justify_end()
        .child(
            div()
                .min_w_0()
                .max_w(px(560.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(14.))
                .bg(hsla(cx.palette().fill))
                .text_role(TextRole::Message, cx)
                .text_color(hsla(cx.palette().text))
                .child(
                    div()
                        .debug_selector(|| "your-words".to_string())
                        .child(SelectableText::new(id, text)),
                ),
        )
        .into_any_element()
}

fn arm_text(index: usize, text: String, cx: &App) -> AnyElement {
    let id = ElementId::NamedInteger("text".into(), index as u64);
    markdown(id, text)
        .selectable(true)
        .text_role(TextRole::Message, cx)
        .text_color(hsla(cx.palette().text))
        .into_any_element()
}

fn notice(text: String, cx: &App) -> AnyElement {
    div()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().border)
        .text_role(TextRole::Body, cx)
        .child(text)
        .into_any_element()
}

pub fn named_line(selector: &'static str, text: String, cx: &App) -> AnyElement {
    div()
        .debug_selector(move || selector.to_string())
        .child(muted(text, cx))
        .into_any_element()
}

fn folder_added(added: &FolderAddedUpdate, cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "folder-added".to_string())
        .flex()
        .flex_col()
        .child(muted(scratch::is_in_this_session(&added.folder), cx))
        .child(muted(scratch::STAYS.to_string(), cx))
        .into_any_element()
}

fn saved_as_a_folder(saved: &SavedAsAFolderUpdate, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let check = Icon::new(IconName::Check)
        .size(px(CHECK_SIZE))
        .text_color(hsla(palette.success));
    let first = div()
        .flex()
        .items_center()
        .gap(px(SPACE_AFTER_CHECK))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text))
        .child(check)
        .child(saved_in(&saved.folder, env::home_dir().as_deref()));
    div()
        .debug_selector(|| "saved-as-a-folder".to_string())
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(first)
        .child(
            div()
                .pl(px(CHECK_SIZE + SPACE_AFTER_CHECK))
                .child(muted(THE_SCRATCH_FOLDER_IS_GONE.to_string(), cx)),
        )
        .into_any_element()
}

pub fn muted(text: String, cx: &App) -> AnyElement {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}
