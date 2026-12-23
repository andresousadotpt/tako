use gpui::{App, Div, FontWeight, ParentElement, Styled, div, px};

use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIZE: f32 = 10.;
const THICK_RING: f32 = 3.;
const THIN_RING: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepMark {
    Done,
    DoneWithACompare,
    Running,
    Waiting,
    Skipped,
}

pub fn step_mark(mark: StepMark, cx: &App) -> Div {
    let palette = cx.palette();
    match mark {
        StepMark::Done => div()
            .flex_none()
            .text_role(TextRole::Detail, cx)
            .font_weight(FontWeight::BOLD)
            .text_color(hsla(palette.success))
            .child("✓"),
        StepMark::DoneWithACompare => circle().bg(hsla(palette.success)),
        StepMark::Running => ring(THICK_RING, palette.tako_blue),
        StepMark::Waiting => ring(THIN_RING, palette.border_strong),
        StepMark::Skipped => dash(palette.muted),
    }
}

fn circle() -> Div {
    div().flex_none().size(px(SIZE)).rounded_full()
}

fn ring(thickness: f32, color: Color) -> Div {
    circle().border(px(thickness)).border_color(hsla(color))
}

fn dash(color: Color) -> Div {
    div().flex_none().w(px(SIZE)).h(px(1.5)).bg(hsla(color))
}
