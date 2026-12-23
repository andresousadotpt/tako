use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, div, px, rems,
};
use gpui_base::ElementExt;
use gpui_component::text::TextViewStyle;
use tako_protocol::ask::FirstMessage;
use tako_protocol::types::SessionId;

use crate::labels;
use crate::markdown::markdown;
use crate::message_log::{self, Log, LogState};
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const WIDTH: f32 = 820.;
const FACT_LINE_HEIGHT: f32 = 22.;
const LOG_HEADING: &str = "Log (last ";
const FENCE: &str = "```";

#[derive(Default)]
pub struct MessageCardState {
    pub log: LogState,
    facts: ScrollHandle,
}

impl MessageCardState {
    pub fn fit(&mut self, room_below: Pixels) -> bool {
        self.log.fit(room_below - self.facts.max_offset().y)
    }
}

pub fn prompt(message: &FirstMessage, notes: &str) -> String {
    if notes.is_empty() {
        message.text.clone()
    } else {
        format!("{}\n\n{notes}", message.text.trim_end())
    }
}

pub fn render(
    session: &SessionId,
    message: &FirstMessage,
    state: &MessageCardState,
    cx: &Context<SessionView>,
) -> AnyElement {
    let (headline, body) = message
        .text
        .split_once('\n')
        .unwrap_or((message.text.as_str(), ""));
    let (facts, log) = facts_and_log(body);
    let palette = cx.palette();
    let facts = markdown(
        ElementId::Name(SharedString::from(format!("first-message-{session}"))),
        facts,
    )
    .style(TextViewStyle::default().paragraph_gap(rems(0.5)))
    .selectable(true)
    .text_role(TextRole::Body, cx)
    .line_height(px(FACT_LINE_HEIGHT))
    .text_color(hsla(palette.text_soft));
    div()
        .debug_selector(|| "message-card".to_string())
        .flex()
        .flex_col()
        .min_h_0()
        .gap_2()
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Heading, cx)
                .text_color(hsla(palette.text))
                .child(headline.replace("**", "")),
        )
        .child(
            div()
                .id("message-facts")
                .debug_selector(|| "message-facts".to_string())
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&state.facts)
                .child(facts),
        )
        .children(log.map(|log| message_log::render(&log, &state.log, cx)))
        .contain_text_selection("message-text")
        .into_any_element()
}

pub fn removed_note(message: &FirstMessage, cx: &App) -> Option<AnyElement> {
    if message.removed == 0 {
        return None;
    }
    let palette = cx.palette();
    let note = div()
        .debug_selector(|| "removed-note".to_string())
        .px(px(10.))
        .py_1()
        .rounded(px(6.))
        .bg(hsla(palette.success_box))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.success))
        .child(labels::secrets_removed(message.removed));
    Some(note.into_any_element())
}

fn facts_and_log(body: &str) -> (String, Option<Log>) {
    let lines: Vec<&str> = body.trim().lines().collect();
    let log = lines
        .windows(2)
        .position(|pair| pair[0].starts_with(LOG_HEADING) && pair[1].starts_with(FENCE));
    let (facts, log) = lines.split_at(log.unwrap_or(lines.len()));
    let facts = facts
        .split(|line| line.trim().is_empty())
        .filter(|paragraph| !paragraph.is_empty())
        .map(paragraph_as_written)
        .collect::<Vec<_>>()
        .join("\n\n");
    (facts, fenced_log(log))
}

fn fenced_log(lines: &[&str]) -> Option<Log> {
    let [_heading, opening, output @ ..] = lines else {
        return None;
    };
    let fence = opening.trim_end_matches(char::is_alphabetic);
    let end = output
        .iter()
        .position(|line| *line == fence)
        .unwrap_or(output.len());
    Some(Log {
        fence: fence.to_string(),
        lines: output[..end].iter().map(|line| line.to_string()).collect(),
    })
}

fn paragraph_as_written(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|line| escaped(line.trim()))
        .collect::<Vec<_>>()
        .join("\\\n")
}

fn escaped(line: &str) -> String {
    line.chars()
        .flat_map(|character| {
            let escape = character.is_ascii_punctuation().then_some('\\');
            escape.into_iter().chain([character])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> FirstMessage {
        FirstMessage {
            text: text.to_string(),
            removed: 0,
        }
    }

    #[test]
    fn your_notes_follow_the_message_after_a_blank_line() {
        let message = message("**It failed.**\n");
        assert_eq!(prompt(&message, "I know."), "**It failed.**\n\nI know.");
    }

    #[test]
    fn with_no_notes_the_prompt_is_the_message_alone() {
        let message = message("**It failed.**\n");
        assert_eq!(prompt(&message, ""), message.text);
    }

    #[test]
    fn each_fact_keeps_its_line_and_its_characters() {
        assert_eq!(
            facts_and_log("\nError: __init__ *failed*\nFolder: ~/api\n"),
            (
                "Error\\: \\_\\_init\\_\\_ \\*failed\\*\\\nFolder\\: \\~\\/api".to_string(),
                None
            )
        );
    }

    #[test]
    fn the_log_keeps_its_lines_as_they_are() {
        let (facts, log) =
            facts_and_log("\nError: no\n\nLog (last 3 lines):\n````text\n_a_\n\n  ```\n````\n");
        assert_eq!(facts, "Error\\: no");
        assert_eq!(
            log,
            Some(Log {
                fence: "````".to_string(),
                lines: vec!["_a_".to_string(), String::new(), "  ```".to_string()],
            })
        );
    }

    #[test]
    fn a_fence_in_an_error_is_text() {
        assert_eq!(
            facts_and_log("Error: a\n```\nb"),
            ("Error\\: a\\\n\\`\\`\\`\\\nb".to_string(), None)
        );
    }
}
