use gpui::{App, Div, FontWeight, ParentElement, Styled, div, px};

use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIZE: f32 = 10.;
const RING: f32 = 3.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepMark {
    Done,
    DoneWithACompare,
    Running,
    Waiting,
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
        StepMark::Running => ring(palette.tako_blue),
        StepMark::Waiting => ring(palette.border_strong),
    }
}

fn circle() -> Div {
    div().flex_none().size(px(SIZE)).rounded_full()
}

fn ring(color: Color) -> Div {
    circle().border(px(RING)).border_color(hsla(color))
}
