use std::ops::Range;

use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, ParentElement, SharedString, Styled, div,
    px, relative,
};
use gpui_component::diff::{
    Diff, DiffChangeIndicator, DiffDecoration, DiffFile, DiffHunkSeparator, DiffLineRange,
    DiffMode, DiffSide, DiffState,
};

use crate::editor::disk_edits::DiskEdits;
use crate::editor::labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FILE: &str = "file";
const LINES_AROUND_A_CHANGE: usize = 4;
const LINES_NEAR_THE_TOP: usize = 200;
const SIDE_PADDING: f32 = 13.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    Code(&'static str),
    Prose,
}

pub struct Compare {
    written: Written,
    edits: DiskEdits,
    diff: Entity<DiffState>,
}

impl Compare {
    pub fn new<V: 'static>(
        theirs: &str,
        yours: &str,
        written: Written,
        cx: &mut Context<V>,
    ) -> Compare {
        let edits = DiskEdits::between(theirs, yours);
        let hunks = edits.hunks(theirs, yours, LINES_AROUND_A_CHANGE);
        let files = parse(&hunks).map(|file| match written {
            Written::Code(language) => file.with_language(language),
            Written::Prose => file,
        });
        let diff = cx.new(|cx| {
            DiffState::new(files, cx)
                .with_mode(DiffMode::Split)
                .with_inline_unit(None)
                .with_context_lines(None)
        });
        Compare {
            written,
            edits,
            diff,
        }
    }

    pub fn render(&self, on_disk: SharedString, cx: &App) -> gpui::Div {
        let palette = cx.palette();
        let heading = |text: SharedString| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(SIDE_PADDING))
                .pt(px(11.))
                .pb(px(8.))
                .truncate()
                .child(text)
        };
        div()
            .debug_selector(|| "compare".to_string())
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .text_role(TextRole::Section, cx)
                    .text_color(hsla(palette.muted))
                    .child(heading(on_disk))
                    .child(heading(labels::YOURS_NOT_SAVED.into())),
            )
            .child(div().flex_1().min_h_0().child(self.render_diff(cx)))
            .child(
                div()
                    .debug_selector(|| "lines-that-differ".to_string())
                    .flex_none()
                    .px(px(SIDE_PADDING))
                    .py(px(9.))
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::lines_that_differ(self.edits.lines_that_differ())),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(0.5))
                    .ml(px(-1.))
                    .w(px(1.))
                    .bg(hsla(palette.border)),
            )
    }

    fn render_diff(&self, cx: &App) -> Diff {
        let palette = cx.palette();
        let theirs = self.bands(DiffSide::Original, self.edits.old_lines(), cx);
        let yours = self.bands(DiffSide::Modified, self.edits.new_lines(), cx);
        let theirs = theirs.map(|band| band.with_background(hsla(palette.error_box)));
        let yours = yours.map(|band| band.with_background(hsla(palette.success_box)));
        let diff = Diff::new(&self.diff)
            .border_0()
            .header_visible(false)
            .sticky_header(false)
            .hunk_separator(DiffHunkSeparator::Simple)
            .change_indicator(DiffChangeIndicator::None)
            .change_background(false)
            .decorations(theirs.chain(yours));
        match self.written {
            Written::Code(_) => diff,
            Written::Prose => diff
                .line_number(false)
                .soft_wrap(true)
                .text_role(TextRole::Body, cx),
        }
    }

    fn bands(
        &self,
        side: DiffSide,
        changed: impl Iterator<Item = Range<usize>>,
        cx: &App,
    ) -> impl Iterator<Item = DiffDecoration> {
        let top = self.diff.read(cx).top_visible_line(side);
        let top = top.map_or(0, |top| top.line());
        let near = top.saturating_sub(LINES_NEAR_THE_TOP)..top + LINES_NEAR_THE_TOP;
        changed
            .filter(move |lines| {
                !lines.is_empty() && lines.start < near.end && lines.end > near.start
            })
            .map(move |lines| {
                DiffDecoration::new(DiffLineRange::new(FILE, side, lines.start + 1, lines.end))
            })
    }
}

fn parse(hunks: &str) -> Option<DiffFile> {
    let patch = format!("diff --git a/{FILE} b/{FILE}\n--- a/{FILE}\n+++ b/{FILE}\n{hunks}");
    match DiffFile::parse(&patch) {
        Ok(mut files) => files.pop(),
        Err(error) => {
            tracing::warn!(%error, "can't compare the two texts");
            None
        }
    }
}
