use std::ops::Range;

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, uniform_list,
};
use tako_protocol::language_server::CallDirection;
use tako_terminal::visible;

#[cfg(test)]
use super::tree::Level;
use super::tree::{Row, Tree};
use super::{CallList, Content, Failure, labels};
use crate::editor::language_server::labels as server_labels;
use crate::editor::view::EditorView;
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::parts::call_row::{self, CallRow, Side, call_row, note_row, rows_box};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::place_list::{self as part, Head, Message};
use crate::parts::tree;

impl EditorView {
    pub(in crate::editor) fn render_the_calls(
        &self,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let list = self.shown_calls()?;
        let (asked, direction) = (&list.question.asked, list.question.direction);
        let side = |id, name, shows| Side {
            id,
            name,
            is_picked: direction == shows,
        };
        let sides = [
            side("callers", labels::CALLERS, CallDirection::Callers),
            side("callees", labels::CALLEES, CallDirection::Callees),
        ];
        let [callers, callees] = call_row::switch(sides, cx);
        let head = Head {
            title: labels::CALLS_OF,
            name: Some(asked.name.clone()),
            switch: Some([
                callers.on_click(cx.listener(|view, _, window, cx| {
                    view.switch_the_calls(CallDirection::Callers, window, cx);
                })),
                callees.on_click(cx.listener(|view, _, window, cx| {
                    view.switch_the_calls(CallDirection::Callees, window, cx);
                })),
            ]),
            count: list.tree().map(|tree| tree.count().into()),
        };
        let close = part::close_button("close-calls", cx)
            .on_click(cx.listener(|view, _, window, cx| view.close_the_calls(window, cx)));
        let message = |title: String, detail: String| {
            let message = Message {
                title: title.into(),
                detail: detail.into(),
                buttons: Vec::new(),
                error: None,
            };
            part::message(message, cx).into_any_element()
        };
        let body = match &list.content {
            Content::Found(tree) => rows(list, tree, cx),
            Content::None => message(
                labels::found_none(direction),
                labels::why_none(direction, &asked.name, self.shown_repo_or_folder()),
            ),
            Content::Waiting => self.waiting(
                asked,
                labels::finding(direction),
                labels::show_when_done(direction),
                cx,
            ),
            Content::Failed(failure) => self.calls_failed(list, *failure, cx),
        };
        let shown = part::place_list(part::head(head, close, cx), body, cx)
            .id("calls")
            .debug_selector(|| "calls".to_string())
            .track_focus(&list.focus)
            .on_key_down(cx.listener(|view, event, window, cx| {
                view.key_pressed_in_the_calls(event, window, cx);
            }));
        Some(shown.into_any_element())
    }

    pub(super) fn why_no_calls(
        &self,
        list: &CallList,
        failure: Failure,
        cx: &App,
    ) -> Option<String> {
        match failure {
            Failure::TheCodeChanged => Some(labels::THE_CODE_CHANGED.to_string()),
            Failure::NoAnswer { has_stopped } => {
                let server = self.server_of(&list.question.asked.file.path, cx)?;
                Some(server_labels::why_no_answer(server.language, has_stopped))
            }
        }
    }

    fn calls_failed(
        &self,
        list: &CallList,
        failure: Failure,
        cx: &Context<EditorView>,
    ) -> AnyElement {
        let secondary = ButtonKind::Secondary;
        let try_again = button("find-calls-again", server_labels::TRY_AGAIN, secondary, cx)
            .debug_selector(|| "find-calls-again".to_string())
            .on_click(cx.listener(|view, _, window, cx| view.ask_for_the_calls_again(window, cx)));
        let ask = button("ask-about-calls", ASK_AN_AGENT, secondary, cx)
            .debug_selector(|| "ask-about-calls".to_string())
            .on_click(cx.listener(|view, _, _, cx| view.ask_an_agent_about_the_calls(cx)));
        let buttons = match failure {
            Failure::TheCodeChanged => Vec::new(),
            Failure::NoAnswer { .. } => vec![try_again, ask],
        };
        let message = Message {
            title: labels::cant_find(list.question.direction).into(),
            detail: self
                .why_no_calls(list, failure, cx)
                .unwrap_or_default()
                .into(),
            buttons,
            error: self.ask_error_about(&list.question.asked.file.path),
        };
        part::message(message, cx).into_any_element()
    }

    fn call_list_row(&self, row: usize, cx: &Context<EditorView>) -> Option<AnyElement> {
        let tree = self.shown_calls()?.tree()?;
        let path = match tree.rows().get(row)? {
            Row::Call(path) => path,
            Row::Note { level, text } => {
                return Some(note_row(*level, text.clone(), cx).into_any_element());
            }
        };
        let call = tree.call(path)?;
        let toggled = path.clone();
        let chevron = call.level.is_open().map(|is_open| {
            tree::chevron(("call-chevron", row).into(), is_open, cx)
                .debug_selector(move || format!("call-chevron-{row}"))
                .on_click(cx.listener(move |view, _, _, cx| {
                    cx.stop_propagation();
                    view.open_or_close_a_level(&toggled, cx);
                }))
        });
        let shown = CallRow {
            level: path.len() - 1,
            name: SharedString::from(visible(&call.function.name)),
            badge: call.badge.clone(),
            place: SharedString::from(visible(&call.place)),
            is_picked: tree.picked() == path,
        };
        let opened = path.clone();
        let row = call_row(shown, chevron, cx)
            .id(("call-row", row))
            .button_named(visible(&call.function.name))
            .debug_selector(move || format!("call-row-{row}"))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_a_call(&opened, window, cx);
            }));
        Some(row.into_any_element())
    }
}

#[cfg(test)]
impl EditorView {
    pub fn show_the_callees(&mut self, window: &gpui::Window, cx: &mut Context<EditorView>) {
        self.switch_the_calls(CallDirection::Callees, window, cx);
    }

    pub fn make_a_level_wait(&mut self, cx: &mut Context<EditorView>) {
        if let Some(tree) = self.call_tree_mut() {
            let picked = tree.picked().clone();
            let _answer = gpui::Task::ready(());
            tree.set_level(&picked, Level::Loading { _answer });
        }
        cx.notify();
    }

    pub fn calls_text(&self) -> Option<Vec<String>> {
        let list = self.shown_calls()?;
        let count = list.tree().map(Tree::count);
        let shown = match (&list.content, list.question.direction) {
            (Content::Waiting, _) => "waiting",
            (Content::None, _) => "none",
            (Content::Failed(_), _) => "failed",
            (Content::Found(_), CallDirection::Callers) => "callers",
            (Content::Found(_), CallDirection::Callees) => "callees",
        };
        let head = [format!("{} {shown}", list.question.asked.name)];
        let head = head.into_iter().chain(count).collect::<Vec<_>>().join(", ");
        let rows = list.tree().into_iter().flat_map(|tree| {
            tree.rows().iter().filter_map(|row| match row {
                Row::Call(path) => {
                    let call = tree.call(path)?;
                    let mark = if tree.picked() == path { ">" } else { " " };
                    let arrow = match call.level.is_open() {
                        Some(true) => "v",
                        Some(false) => "+",
                        None => " ",
                    };
                    let level = "  ".repeat(path.len() - 1);
                    let name = visible(&call.function.name);
                    Some(format!("{mark}{level}{arrow} {name} {}", call.place))
                }
                Row::Note { level, text } => Some(format!(" {}  {text}", "  ".repeat(*level))),
            })
        });
        Some([head].into_iter().chain(rows).collect())
    }
}

fn rows(list: &CallList, tree: &Tree, cx: &Context<EditorView>) -> AnyElement {
    let rows = uniform_list(
        "call-rows",
        tree.rows().len(),
        cx.processor(|view: &mut EditorView, shown: Range<usize>, _, cx| {
            let empty = || div().into_any_element();
            let row = |row| view.call_list_row(row, cx).unwrap_or_else(empty);
            shown.map(row).collect()
        }),
    )
    .track_scroll(&list.scroll)
    .size_full();
    part::scrolling_rows(rows_box().child(rows), &list.scroll, cx).into_any_element()
}
