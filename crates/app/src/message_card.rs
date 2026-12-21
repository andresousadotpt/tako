use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, div, px, rems,
};
use gpui_component::text::{TextView, TextViewStyle};
use tako_protocol::ask::FirstMessage;
use tako_protocol::types::SessionId;

use crate::labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const WIDTH: f32 = 820.;
const LINES_BEFORE_SCROLL: f32 = 16.;
const FACT_LINE_HEIGHT: f32 = 22.;
const LOG_LINE_HEIGHT: f32 = 20.;
const LOG_HEADING: &str = "Log (last ";
const FENCE: &str = "```";

pub fn prompt(message: &FirstMessage, notes: &str) -> String {
    if notes.is_empty() {
        message.text.clone()
    } else {
        format!("{}\n\n{notes}", message.text.trim_end())
    }
}

pub fn render(session: &SessionId, message: &FirstMessage, cx: &App) -> AnyElement {
    let (headline, body) = message
        .text
        .split_once('\n')
        .unwrap_or((message.text.as_str(), ""));
    let palette = cx.palette();
    let body = TextView::markdown(
        ElementId::Name(SharedString::from(format!("first-message-{session}"))),
        as_shown(body),
    )
    .style(
        TextViewStyle::default()
            .paragraph_gap(rems(0.5))
            .code_block(log_box(cx)),
    )
    .selectable(true)
    .text_role(TextRole::Body, cx)
    .line_height(px(FACT_LINE_HEIGHT))
    .text_color(hsla(palette.text_soft));
    div()
        .id("message-card")
        .debug_selector(|| "message-card".to_string())
        .flex()
        .flex_col()
        .gap_2()
        .max_h(px(FACT_LINE_HEIGHT * LINES_BEFORE_SCROLL))
        .overflow_y_scroll()
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Heading, cx)
                .text_color(hsla(palette.text))
                .child(headline.replace("**", "")),
        )
        .child(div().flex_none().child(body))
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

fn log_box(cx: &App) -> StyleRefinement {
    let palette = cx.palette();
    StyleRefinement::default()
        .px(px(12.))
        .py(px(10.))
        .rounded(px(6.))
        .border_color(hsla(palette.log_box))
        .bg(hsla(palette.log_box))
        .text_role(TextRole::Mono, cx)
        .line_height(px(LOG_LINE_HEIGHT))
        .text_color(hsla(palette.log_text))
}

fn as_shown(body: &str) -> String {
    let lines: Vec<&str> = body.trim().lines().collect();
    let log = lines
        .windows(2)
        .position(|pair| pair[0].starts_with(LOG_HEADING) && pair[1].starts_with(FENCE));
    let (facts, log) = lines.split_at(log.unwrap_or(lines.len()));
    let facts = facts
        .split(|line| line.trim().is_empty())
        .filter(|paragraph| !paragraph.is_empty())
        .map(paragraph_as_written);
    let log = match log {
        [heading, fence, output @ ..] => {
            let fence = fence.trim_end_matches(char::is_alphabetic);
            Some(format!("{fence}\n{heading}\n{}", output.join("\n")))
        }
        _ => None,
    };
    facts.chain(log).collect::<Vec<_>>().join("\n\n")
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
            as_shown("\nError: __init__ *failed*\nFolder: ~/api\n"),
            "Error\\: \\_\\_init\\_\\_ \\*failed\\*\\\nFolder\\: \\~\\/api"
        );
    }

    #[test]
    fn the_log_stays_as_it_is_with_its_heading_in_the_box() {
        assert_eq!(
            as_shown("\nError: no\n\nLog (last 2 lines):\n```text\n_a_\n\n*b*\n```\n"),
            "Error\\: no\n\n```\nLog (last 2 lines):\n_a_\n\n*b*\n```"
        );
    }

    #[test]
    fn a_fence_in_an_error_is_text() {
        assert_eq!(as_shown("Error: a\n```\nb"), "Error\\: a\\\n\\`\\`\\`\\\nb");
    }
}
