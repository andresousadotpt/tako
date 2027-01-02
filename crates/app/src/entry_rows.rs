use std::path::Path;
use std::rc::Rc;

use agent_client_protocol_schema::v1::ToolCallLocation;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::ActiveTheme;
use tako_app::transcript::{Entry, ToolContent, ToolEntry};

use crate::labels;
use crate::markdown::markdown;
use crate::parts::button::NamedButton;
use crate::path_link::PathLinks;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::tool_title::without_shown_paths;

pub type Toggle = Rc<dyn Fn(usize, &mut App)>;

pub struct EntryRow<'a> {
    pub index: usize,
    pub is_open: bool,
    pub toggle: Toggle,
    pub worktree: &'a Path,
    pub links: PathLinks<'a>,
}

pub fn what_an_agent_did(entry: &Entry, row: &EntryRow, cx: &App) -> Option<AnyElement> {
    Some(match entry {
        Entry::Text(text) => agent_text(row.index, text.clone(), cx),
        Entry::Thought(text) => thought(text.clone(), row, cx),
        Entry::Tool(call) => tool(call, row, cx),
        Entry::Notice(text) => notice(text.clone(), cx),
        _ => return None,
    })
}

fn thought(text: String, row: &EntryRow, cx: &App) -> AnyElement {
    let body = row.is_open.then(|| {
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
        .child(folding_line(row, labels::THOUGHT.to_string(), None, cx))
        .children(body)
        .into_any_element()
}

fn tool(tool: &ToolEntry, row: &EntryRow, cx: &App) -> AnyElement {
    let status = labels::tool_status(tool.status);
    let title = without_shown_paths(tool, row.worktree);
    let line = format!("{status} {title}");
    let links = &row.links;
    let details = (!tool.locations.is_empty()).then(|| locations(links, &tool.locations, cx));
    let content = row.is_open.then(|| {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pl_4()
            .text_role(TextRole::Mono, cx)
            .text_color(hsla(cx.palette().muted))
            .children(tool.content.iter().enumerate().map(|(place, content)| {
                let place = tool.locations.len() + place;
                tool_content(links, place, content, cx)
            }))
    });
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(folding_line(row, line, details, cx))
        .children(content)
        .into_any_element()
}

fn folding_line(
    row: &EntryRow,
    text: String,
    details: Option<AnyElement>,
    cx: &App,
) -> impl IntoElement {
    let (index, toggle) = (row.index, Rc::clone(&row.toggle));
    let arrow = if row.is_open { "▾" } else { "▸" };
    div()
        .id(ElementId::NamedInteger("fold".into(), index as u64))
        .button_named(text.clone())
        .debug_selector(move || format!("fold-{index}"))
        .flex()
        .gap_2()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .cursor_pointer()
        .on_click(move |_, _, cx| toggle(index, cx))
        .child(arrow)
        .child(text)
        .children(details)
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

fn agent_text(index: usize, text: String, cx: &App) -> AnyElement {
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
