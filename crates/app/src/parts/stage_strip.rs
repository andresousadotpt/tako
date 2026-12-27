use gpui::{
    App, Bounds, Div, InteractiveElement, ParentElement, PathBuilder, Pixels, SharedString, Styled,
    Window, canvas, div, point, px,
};

use crate::parts::step_mark::{StepMark, step_mark};
use crate::text_width::text_width;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 26.;
const DOT: f32 = 7.;
const SPACE_WITH_A_MARK: f32 = 38.;
const SPACE_WITH_NO_MARK: f32 = 24.;
const LINK: f32 = 18.;
const AFTER_THE_NAME: f32 = 16.;
const WAY_BACK_TOP: f32 = 31.;
const WAY_BACK_HEIGHT: f32 = 14.;
const HEIGHT_WITH_A_WAY_BACK: f32 = 66.;
const ARROW: f32 = 8.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageLook {
    Done,
    Now,
    NeedsYou,
    Failed,
    Next,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagePill {
    pub label: SharedString,
    pub look: StageLook,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayBack {
    pub from: usize,
    pub to: usize,
    pub label: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageStrip {
    pub name: Option<SharedString>,
    pub pills: Vec<StagePill>,
    pub way_back: Option<WayBack>,
}

struct Colors {
    fill: Option<Color>,
    edge: Color,
    text: Color,
    dot: Option<Color>,
}

impl StageLook {
    fn role(self) -> TextRole {
        match self {
            StageLook::Done | StageLook::Next => TextRole::Detail,
            StageLook::Now | StageLook::NeedsYou | StageLook::Failed => TextRole::Button,
        }
    }

    fn colors(self, cx: &App) -> Colors {
        let palette = cx.palette();
        match self {
            StageLook::Done => Colors {
                fill: Some(palette.success_box),
                edge: palette.success_border,
                text: palette.text_soft,
                dot: None,
            },
            StageLook::Now => Colors {
                fill: Some(palette.ice),
                edge: palette.tako_blue,
                text: palette.text,
                dot: Some(palette.tako_blue),
            },
            StageLook::NeedsYou => Colors {
                fill: Some(palette.soon_box),
                edge: palette.soon_border,
                text: palette.text,
                dot: Some(palette.soon),
            },
            StageLook::Failed => Colors {
                fill: Some(palette.error_box),
                edge: palette.error_border,
                text: palette.error,
                dot: Some(palette.error),
            },
            StageLook::Next => Colors {
                fill: None,
                edge: palette.border,
                text: palette.muted,
                dot: None,
            },
        }
    }
}

impl StagePill {
    fn width(&self, window: &Window, cx: &App) -> f32 {
        let space = if self.look == StageLook::Next {
            SPACE_WITH_NO_MARK
        } else {
            SPACE_WITH_A_MARK
        };
        text_width(&self.label, self.look.role(), window, cx) + space
    }
}

impl StageStrip {
    pub fn width(&self, window: &Window, cx: &App) -> f32 {
        let pills: f32 = self.pills.iter().map(|pill| pill.width(window, cx)).sum();
        let links = LINK * self.pills.len().saturating_sub(1) as f32;
        self.start(window, cx) + pills + links
    }

    fn start(&self, window: &Window, cx: &App) -> f32 {
        self.name.as_ref().map_or(0., |name| {
            text_width(name, TextRole::Label, window, cx) + AFTER_THE_NAME
        })
    }

    fn middle_of(&self, pill: usize, window: &Window, cx: &App) -> f32 {
        let before = self.pills.iter().take(pill);
        let before: f32 = before.map(|pill| pill.width(window, cx) + LINK).sum();
        let own = self
            .pills
            .get(pill)
            .map_or(0., |pill| pill.width(window, cx));
        self.start(window, cx) + before + own / 2.
    }

    pub fn render(&self, window: &Window, cx: &App) -> Div {
        let pills = self.pills.iter().enumerate().map(|(place, stage)| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .children((place > 0).then(|| link(cx)))
                .child(pill(stage, stage.width(window, cx), cx))
        });
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_y(px(6.))
            .children(self.name.clone().map(|name| {
                div()
                    .flex_none()
                    .pr(px(AFTER_THE_NAME))
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(name)
            }))
            .children(pills);
        let strip = div()
            .debug_selector(|| "stage-strip".to_string())
            .relative()
            .child(row);
        match &self.way_back {
            Some(back) => {
                let to = self.middle_of(back.to, window, cx);
                let from = self.middle_of(back.from, window, cx);
                strip.min_h(px(HEIGHT_WITH_A_WAY_BACK)).child(way_back(
                    to,
                    from,
                    back.label.clone(),
                    cx,
                ))
            }
            None => strip,
        }
    }
}

fn pill(stage: &StagePill, width: f32, cx: &App) -> Div {
    let colors = stage.look.colors(cx);
    let selector = format!("stage-{}", stage.label);
    let dot = colors.dot.map(|color| {
        div()
            .flex_none()
            .size(px(DOT))
            .rounded_full()
            .bg(hsla(color))
    });
    let tick = (stage.look == StageLook::Done).then(|| step_mark(StepMark::Done, cx));
    let pill = div()
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .w(px(width))
        .h(px(HEIGHT))
        .rounded_full()
        .border_1()
        .border_color(hsla(colors.edge))
        .text_role(stage.look.role(), cx)
        .text_color(hsla(colors.text))
        .children(dot)
        .children(tick)
        .child(stage.label.clone());
    match colors.fill {
        Some(fill) => pill.bg(hsla(fill)),
        None => pill,
    }
}

fn link(cx: &App) -> Div {
    div()
        .flex_none()
        .w(px(LINK - 6.))
        .h(px(1.))
        .mx(px(3.))
        .bg(hsla(cx.palette().border_strong))
}

fn way_back(to: f32, from: f32, label: SharedString, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "way-back".to_string())
        .absolute()
        .left(px(to))
        .top(px(WAY_BACK_TOP))
        .w(px(from - to))
        .child(
            div()
                .w_full()
                .h(px(WAY_BACK_HEIGHT))
                .border_l_1()
                .border_r_1()
                .border_b_1()
                .border_dashed()
                .border_color(hsla(palette.soon_border)),
        )
        .child(arrow(palette.soon_border))
        .child(
            div()
                .w_full()
                .pt(px(5.))
                .flex()
                .justify_center()
                .whitespace_nowrap()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.soon))
                .child(label),
        )
}

fn arrow(color: Color) -> Div {
    let drawing = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let half = bounds.size.width / 2.;
            let (left, top) = (bounds.left(), bounds.top());
            let mut path = PathBuilder::stroke(px(1.4));
            path.move_to(point(left, top + half));
            path.line_to(point(left + half, top));
            path.line_to(point(bounds.right(), top + half));
            if let Ok(path) = path.build() {
                window.paint_path(path, hsla(color));
            }
        },
    )
    .size_full();
    div()
        .absolute()
        .top(px(-2.))
        .left(px(-ARROW / 2. + 0.5))
        .size(px(ARROW))
        .child(drawing)
}
