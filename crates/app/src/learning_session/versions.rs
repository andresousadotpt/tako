use std::collections::BTreeSet;

use gpui::prelude::FluentBuilder;
use gpui::{App, Div, FontFeatures, InteractiveElement, ParentElement, Styled, div, px};
use imara_diff::{Algorithm, Diff, InternedInput};
use tako_protocol::blank::Versions;
use tako_terminal::visible_lines;

use super::row::title;
use crate::labels::learning_session as texts;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LINE: f32 = 19.;
const NARROWEST: f32 = 250.;
const FOR_THE_NUMBER: f32 = 18.;

#[derive(Debug, Default, PartialEq, Eq)]
struct Changed {
    yours: BTreeSet<usize>,
    writers: BTreeSet<usize>,
}

impl Changed {
    fn between(yours: &str, writers: &str) -> Changed {
        let input = InternedInput::new(yours, writers);
        let mut diff = Diff::compute(Algorithm::Histogram, &input);
        diff.postprocess_lines(&input);
        let mut changed = Changed::default();
        for hunk in diff.hunks() {
            changed.yours.extend(hunk.before.map(|line| line as usize));
            changed.writers.extend(hunk.after.map(|line| line as usize));
        }
        changed
    }
}

pub fn side_by_side(versions: &Versions, cx: &App) -> Div {
    let writers = visible_lines(&versions.writers);
    let yours = versions.yours.as_deref().map(visible_lines);
    let changed = yours.as_ref().map(|yours| {
        let ends = |text: &str| format!("{}\n", text.trim_end());
        Changed::between(&ends(yours), &ends(&writers))
    });
    let changed = changed.unwrap_or_default();
    let yours = yours.map(|yours| {
        version(texts::YOURS, &yours, &changed.yours, cx)
            .debug_selector(|| "your-version".to_string())
    });
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(px(12.))
        .children(yours)
        .child(
            version(texts::THE_WRITERS, &writers, &changed.writers, cx)
                .debug_selector(|| "the-writers-version".to_string()),
        )
}

fn version(name: &'static str, code: &str, changed: &BTreeSet<usize>, cx: &App) -> Div {
    let palette = cx.palette();
    let lines = code.trim_end().lines().enumerate();
    let lines = lines.map(|(place, text)| {
        div()
            .flex()
            .gap(px(10.))
            .px(px(10.))
            .when(changed.contains(&place), |line| line.bg(hsla(palette.ice)))
            .child(
                div()
                    .flex_none()
                    .w(px(FOR_THE_NUMBER))
                    .text_right()
                    .text_color(hsla(palette.faint))
                    .child((place + 1).to_string()),
            )
            .child(div().min_w_0().child(text.to_string()))
    });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(NARROWEST))
        .gap(px(5.))
        .child(title(name, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .py(px(6.))
                .overflow_hidden()
                .rounded(px(7.))
                .border_1()
                .border_color(hsla(palette.border))
                .bg(hsla(palette.subtle))
                .text_role(TextRole::MonoSmall, cx)
                .line_height(px(LINE))
                .font_features(FontFeatures::disable_ligatures())
                .text_color(hsla(palette.text))
                .children(lines),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_tinted_on_the_side_it_differs() {
        let changed = Changed::between("a\nb\nc\n", "a\nx\ny\nc\n");
        assert_eq!(changed.yours, BTreeSet::from([1]));
        assert_eq!(changed.writers, BTreeSet::from([1, 2]));
        assert_eq!(Changed::between("a\n", "a\n"), Changed::default());
    }
}
