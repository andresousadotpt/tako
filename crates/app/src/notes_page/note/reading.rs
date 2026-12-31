use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{App, ElementId, Pixels, SharedString, StyleRefinement, Styled, px, rems};
use gpui_component::highlighter::HighlightTheme;
use gpui_component::text::{TextView, TextViewStyle};

use crate::markdown::{markdown, open_web_and_mail_links};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LETTERS_IN_A_ROW: usize = 90;

pub fn note_text(id: impl Into<ElementId>, text: impl Into<SharedString>, cx: &App) -> TextView {
    let palette = cx.palette();
    let mono = TextRole::Mono.style();
    let code = StyleRefinement::default()
        .bg(hsla(palette.log_box))
        .text_color(hsla(palette.log_text))
        .px(px(14.))
        .py(px(12.))
        .border_0()
        .rounded(px(6.))
        .font_family(TextRole::Mono.font(cx).family)
        .text_size(px(mono.size))
        .line_height(px(20.));
    let mut style = TextViewStyle::default()
        .paragraph_gap(rems(0.625))
        .heading_font_size(size_of_a_heading)
        .code_block(code);
    style.highlight_theme = HighlightTheme::default_dark();
    markdown(id, text)
        .style(style)
        .code_block_actions(|_, _, _| gpui::Empty)
        .text_role(TextRole::Message, cx)
        .text_color(hsla(palette.text))
}

pub(super) fn note_text_to_press(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    pressed_a_link: &Arc<AtomicBool>,
    cx: &App,
) -> TextView {
    let pressed = pressed_a_link.clone();
    note_text(id, text, cx)
        .selectable(true)
        .on_link_click(move |address, click, window, cx| {
            pressed.store(true, Ordering::Relaxed);
            open_web_and_mail_links(address, click, window, cx);
        })
}

fn size_of_a_heading(level: u8, _: Pixels) -> Pixels {
    match level {
        1 => px(22.),
        2 => px(16.),
        _ => px(14.),
    }
}

pub(super) fn end_of_the_line_at(text: &str, share: f32) -> usize {
    let rows = |line: &str| match line.chars().count() {
        0 => 0.4,
        letters => letters.div_ceil(LETTERS_IN_A_ROW) as f32,
    };
    let all: f32 = text.split('\n').map(rows).sum();
    let wanted = share.clamp(0., 1.) * all;
    let mut above = 0.;
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        let line_text = line.strip_suffix('\n').unwrap_or(line);
        above += rows(line_text);
        end += line_text.len();
        if above >= wanted && !line_text.is_empty() {
            return end;
        }
        end += line.len() - line_text.len();
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Keys\n\nFirst.\n\nLast.\n";

    #[test]
    fn a_click_goes_to_the_end_of_the_line_near_it() {
        let line_at = |share| {
            let end = end_of_the_line_at(TEXT, share);
            TEXT[..end].lines().last().unwrap_or_default()
        };
        assert_eq!(line_at(0.), "# Keys");
        assert_eq!(line_at(0.5), "First.");
        assert_eq!(line_at(0.9), "Last.");
    }

    #[test]
    fn a_click_under_the_text_goes_to_its_end() {
        assert_eq!(end_of_the_line_at(TEXT, 2.), TEXT.len());
        assert_eq!(end_of_the_line_at("", 0.5), 0);
    }
}
