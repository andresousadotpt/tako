use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, div, px,
};
use gpui_component::ActiveTheme;
use gpui_component::text::TextView;
use tako_app::transcript::{Entry, ToolEntry};
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels;
use crate::session_view::SessionView;

pub struct Rows {
    pub connection: Entity<Connection>,
    pub view: WeakEntity<SessionView>,
    pub session: SessionId,
    pub arm: ArmId,
}

enum Row {
    Entry(Entry),
    Failure(ArmFailed),
}

impl Rows {
    pub fn render(&self, index: usize, cx: &mut App) -> AnyElement {
        let Some((row, worktree)) = self.row(index, cx) else {
            return div().into_any_element();
        };
        let open = self
            .view
            .upgrade()
            .is_some_and(|view| view.read(cx).is_open(index));
        let element = match row {
            Row::Entry(Entry::You(text)) => you(text, cx),
            Row::Entry(Entry::Text(text)) => markdown(index, text),
            Row::Entry(Entry::Thought(text)) => self.thought(index, text, open, cx),
            Row::Entry(Entry::Tool(tool)) => self.tool(index, &tool, &worktree, open, cx),
            Row::Entry(Entry::Notice(text)) => notice(text, cx),
            Row::Entry(Entry::TurnEnded(reason)) => muted(labels::turn_ended(&reason), cx),
            Row::Failure(failure) => failed(&failure, cx),
        };
        div()
            .debug_selector(move || format!("entry-{index}"))
            .px_4()
            .py_1()
            .child(element)
            .into_any_element()
    }

    fn row(&self, index: usize, cx: &App) -> Option<(Row, PathBuf)> {
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(&self.session)?;
        let worktree = live
            .arm_info(&self.arm)
            .map(|info| info.worktree.clone())
            .unwrap_or_default();
        let arm = live.arm(&self.arm)?;
        let entries = arm.transcript().entries();
        let row = match entries.get(index) {
            Some(entry) => Row::Entry(entry.clone()),
            None => Row::Failure(arm.failure()?.clone()),
        };
        Some((row, worktree))
    }

    fn thought(&self, index: usize, text: String, open: bool, cx: &App) -> AnyElement {
        let body = open.then(|| {
            div()
                .pl_4()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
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
                .font_family("JetBrains Mono")
                .text_xs()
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
            .text_sm()
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                view.update(cx, |view, cx| view.toggle_entry(index, cx))
                    .ok();
            })
            .child(div().text_color(cx.theme().muted_foreground).child(arrow))
            .child(text)
            .children(
                details.map(|details| div().text_color(cx.theme().muted_foreground).child(details)),
            )
    }
}

fn you(text: String, cx: &App) -> AnyElement {
    div()
        .flex()
        .justify_end()
        .child(
            div()
                .max_w(px(560.))
                .px_3()
                .py_2()
                .rounded(px(8.))
                .bg(cx.theme().secondary)
                .text_sm()
                .child(text),
        )
        .into_any_element()
}

fn markdown(index: usize, text: String) -> AnyElement {
    let id = ElementId::NamedInteger("text".into(), index as u64);
    TextView::markdown(id, SharedString::from(text))
        .selectable(true)
        .text_sm()
        .into_any_element()
}

fn notice(text: String, cx: &App) -> AnyElement {
    div()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().border)
        .text_sm()
        .child(text)
        .into_any_element()
}

fn muted(text: String, cx: &App) -> AnyElement {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

fn failed(failure: &ArmFailed, cx: &App) -> AnyElement {
    div()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().danger)
        .text_sm()
        .text_color(cx.theme().danger)
        .font_weight(FontWeight::MEDIUM)
        .child(labels::arm_failed(failure))
        .into_any_element()
}
