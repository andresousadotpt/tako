use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use gpui_component::ActiveTheme;
use gpui_component::text::TextView;
use tako_app::transcript::{Entry, ToolEntry};
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels;
use crate::parts::error_line::error_line;
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub struct Rows {
    pub connection: Entity<Connection>,
    pub view: WeakEntity<SessionView>,
    pub session: SessionId,
    pub arm: ArmId,
}

enum Row {
    Entry(Entry),
    WaitsForTheLimit,
    Failure(ArmFailed),
    Arms,
}

struct ArmOf {
    worktree: PathBuf,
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
        let element = match row {
            Row::Entry(Entry::You(text)) => you(text, cx),
            Row::Entry(Entry::Text(text)) => markdown(index, text, cx),
            Row::Entry(Entry::Thought(text)) => self.thought(index, text, open, cx),
            Row::Entry(Entry::Tool(tool)) => self.tool(index, &tool, &arm.worktree, open, cx),
            Row::Entry(Entry::Notice(text)) => notice(text, cx),
            Row::Entry(Entry::TurnEnded(reason)) => muted(labels::turn_ended(&reason), cx),
            Row::WaitsForTheLimit => self.waits_for_the_limit(cx),
            Row::Failure(failure) => self.failed(&failure, cx),
            Row::Arms => return self.arms(cx),
        };
        div()
            .debug_selector(move || format!("entry-{index}"))
            .child(element)
            .into_any_element()
    }

    fn row(&self, index: usize, cx: &App) -> Option<(Row, ArmOf)> {
        let connection = self.connection.read(cx);
        let sessions = connection.live_sessions();
        let live = sessions.session(&self.session)?;
        let arm_of = ArmOf {
            worktree: live
                .arm_info(&self.arm)
                .map(|info| info.worktree.clone())
                .unwrap_or_default(),
        };
        let arm = live.arm(&self.arm)?;
        let entries = arm.transcript().entries();
        if let Some(entry) = entries.get(index) {
            return Some((Row::Entry(entry.clone()), arm_of));
        }
        let waits = live
            .waits_for_the_limit(&self.arm)
            .then_some(Row::WaitsForTheLimit);
        let failure = arm
            .failure()
            .map(|failure| Row::Failure(failure.failed.clone()));
        let arms = (!live.info().arms.is_empty()).then_some(Row::Arms);
        let row = waits
            .into_iter()
            .chain(failure)
            .chain(arms)
            .nth(index - entries.len())?;
        Some((row, arm_of))
    }

    fn arms(&self, cx: &App) -> AnyElement {
        self.view
            .upgrade()
            .and_then(|view| view.read(cx).arms_row(self.view.clone(), cx))
            .unwrap_or_else(|| div().into_any_element())
    }

    fn failed(&self, failure: &ArmFailed, cx: &App) -> AnyElement {
        let view = self.view.clone();
        let arm = self.arm.clone();
        let ask = Rc::new(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.ask_an_agent(&arm, cx)).ok();
        });
        let ask_error = self
            .view
            .upgrade()
            .and_then(|view| view.read(cx).ask_error_of(&self.arm).cloned());
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(error_line(
                "ask-an-agent",
                labels::arm_failed(failure),
                ask,
                cx,
            ))
            .children(ask_error.map(|error| {
                div()
                    .debug_selector(|| "ask-error".to_string())
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().error))
                    .child(error)
            }))
            .into_any_element()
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
        worktree: &Path,
        open: bool,
        cx: &App,
    ) -> AnyElement {
        let line = format!("{} {}", labels::tool_status(tool.status), tool.title);
        let locations = labels::tool_locations(&tool.locations, worktree);
        let details = (!locations.is_empty()).then_some(locations);
        let content = open.then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .pl_4()
                .text_role(TextRole::Mono, cx)
                .children(
                    tool.content
                        .iter()
                        .map(|content| div().child(labels::tool_content(content, worktree))),
                )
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
        details: Option<String>,
        cx: &App,
    ) -> impl IntoElement {
        let view = self.view.clone();
        let arrow = if open { "▾" } else { "▸" };
        div()
            .id(ElementId::NamedInteger("fold".into(), index as u64))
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

fn you(text: String, cx: &App) -> AnyElement {
    div()
        .flex()
        .justify_end()
        .child(
            div()
                .max_w(px(560.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(14.))
                .bg(hsla(cx.palette().fill))
                .text_role(TextRole::Message, cx)
                .text_color(hsla(cx.palette().text))
                .child(text),
        )
        .into_any_element()
}

fn markdown(index: usize, text: String, cx: &App) -> AnyElement {
    let id = ElementId::NamedInteger("text".into(), index as u64);
    TextView::markdown(id, SharedString::from(text))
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

fn muted(text: String, cx: &App) -> AnyElement {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}
