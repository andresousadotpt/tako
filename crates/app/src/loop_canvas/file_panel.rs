use std::ops::Range;

use gpui::{
    App, AppContext, Context, Div, Entity, InteractiveElement, ParentElement, Styled, Window, div,
    px, relative,
};
use gpui_component::input::{
    Editor, EditorState, GutterStyle, LineDecoration, LineDecorationProvider,
};
use tako_terminal::visible;

use super::{LoopCanvas, labels, models};
use crate::parts::repo_badge::repo_name;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const GRAMMAR: &str = "yaml";
const WIDEST: f32 = 336.;
const NARROWEST: f32 = 220.;
const SHARE: f32 = 0.302;
const HEAD: f32 = 36.;
const LINE: f32 = 20.;
const SIDE: f32 = 14.;
const EDITORS_OWN_PADDING: f32 = 6.;

pub(super) struct LitLine {
    row: usize,
    is_a_mistake: bool,
}

impl LitLine {
    pub fn picked(line: usize) -> LitLine {
        LitLine {
            row: line.saturating_sub(1),
            is_a_mistake: false,
        }
    }

    pub fn mistake(line: usize) -> LitLine {
        LitLine {
            is_a_mistake: true,
            ..LitLine::picked(line)
        }
    }
}

impl LineDecorationProvider for LitLine {
    fn line_decorations(&self, rows: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let palette = cx.palette();
        let color = match self.is_a_mistake {
            true => palette.error_box,
            false => palette.ice,
        };
        let line = LineDecoration::new(self.row).with_background(hsla(color));
        rows.contains(&self.row)
            .then_some(line)
            .into_iter()
            .collect()
    }
}

pub(super) fn text_field(window: &mut Window, cx: &mut Context<LoopCanvas>) -> Entity<EditorState> {
    cx.new(|cx| {
        EditorState::new(window, cx)
            .language(GRAMMAR)
            .line_number(false)
            .soft_wrap(false)
            .folding(false)
            .indent_guides(false)
            .match_brackets(false)
    })
}

pub(super) fn show_text(
    field: &Entity<EditorState>,
    text: &str,
    window: &mut Window,
    cx: &mut Context<LoopCanvas>,
) {
    let old = field.read(cx).value();
    if old.as_ref() == text {
        return;
    }
    let (changed, new) = what_changed(&old, text);
    let is_all_new = old.is_empty();
    let (new, text) = (new.to_string(), text.to_string());
    field.update(cx, |field, cx| {
        if is_all_new {
            field.set_value(text, window, cx);
        } else {
            field.set_selected_range(changed, cx);
            field.replace(new, window, cx);
        }
    });
}

fn what_changed<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let same = |(old, new): &(char, char)| old == new;
    let start: usize = old
        .chars()
        .zip(new.chars())
        .take_while(same)
        .map(|(letter, _)| letter.len_utf8())
        .sum();
    let end: usize = old[start..]
        .chars()
        .rev()
        .zip(new[start..].chars().rev())
        .take_while(same)
        .map(|(letter, _)| letter.len_utf8())
        .sum();
    (start..old.len() - end, &new[start..new.len() - end])
}

impl LoopCanvas {
    pub(super) fn file_panel(&self, cx: &Context<LoopCanvas>) -> Div {
        let palette = cx.palette();
        let editor = Editor::new(&self.file)
            .readonly(self.is_shipped())
            .appearance(false)
            .bordered(false)
            .gutter_style(GutterStyle::default().with_gap(px(SIDE)))
            .text_role(TextRole::MonoSmall, cx)
            .line_height(px(LINE))
            .size_full();
        div()
            .debug_selector(|| "loop-file".to_string())
            .flex()
            .flex_col()
            .flex_none()
            .w(relative(SHARE))
            .min_w(px(NARROWEST))
            .max_w(px(WIDEST))
            .h_full()
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .overflow_hidden()
            .child(self.file_head(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .py(px(4.))
                    .ml(px(-EDITORS_OWN_PADDING))
                    .mr(px(-2. * EDITORS_OWN_PADDING))
                    .child(editor),
            )
            .children(self.file_foot(cx))
    }

    fn file_head(&self, cx: &Context<LoopCanvas>) -> Div {
        let palette = cx.palette();
        let path = self.text.as_ref().and_then(|text| text.path.as_deref());
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(HEAD))
            .px(px(SIDE))
            .bg(hsla(palette.subtle))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::path(path, &self.name)),
            )
            .children(self.state_of_the_file(cx))
    }

    fn state_of_the_file(&self, cx: &Context<LoopCanvas>) -> Option<Div> {
        let palette = cx.palette();
        if self.is_shipped() || self.text.is_none() || self.mistake.is_some() {
            return None;
        }
        let is_saved = self.waiting.is_empty() && self.unsaved_text(cx).is_none();
        let (word, color) = match is_saved {
            true => (labels::SYNCED, palette.success),
            false => (labels::SAVING, palette.muted),
        };
        let dot = div()
            .flex_none()
            .size(px(8.))
            .rounded_full()
            .bg(hsla(color));
        Some(
            div()
                .debug_selector(move || format!("file-{word}"))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(color))
                .child(dot)
                .child(word),
        )
    }

    fn file_foot(&self, cx: &Context<LoopCanvas>) -> Option<Div> {
        let palette = cx.palette();
        let fields = self.shown.fields.as_ref()?;
        let swap = models::swaps(&self.arms, fields).map(|swap| {
            let folder = swap.folder.display().to_string();
            let repo = repo_name(&folder);
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text_soft))
                .child(labels::swaps(&visible(repo), &swap.arm, &swap.of))
        });
        let both_sides = (!self.is_shipped()).then(|| {
            div()
                .text_role(TextRole::Detail, cx)
                .line_height(px(18.))
                .text_color(hsla(palette.muted))
                .child(labels::EDIT_EITHER_SIDE)
        });
        (swap.is_some() || both_sides.is_some()).then(|| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(4.))
                .p(px(SIDE))
                .bg(hsla(palette.subtle))
                .children(both_sides)
                .children(swap)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_part_that_changed_is_replaced() {
        assert_eq!(what_changed("a: 1\nb: 2\n", "a: 1\nb: 3\n"), (8..9, "3"));
        assert_eq!(what_changed("aa", "aaa"), (2..2, "a"));
        assert_eq!(what_changed("é1", "é2"), (2..3, "2"));
        assert_eq!(what_changed("one\n", ""), (0..4, ""));
    }
}
