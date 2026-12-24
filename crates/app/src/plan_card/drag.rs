use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, DragMoveEvent, Hsla, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled,
    Window, div, point, px,
};
use tako_protocol::task::{PlanState, Step, StepId};

use crate::labels;
use crate::parts::grip::{GripSize, grip};
use crate::parts::repo_badge::BadgeSize;
use crate::plan_card::PlanCard;
use crate::plan_card::edit::step_badge;
use crate::plan_card::order::{self, Move};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDEST_PREVIEW: Pixels = px(534.);
const LINE_INSET: Pixels = px(11.);
const DOT: Pixels = px(7.);

#[derive(Clone)]
pub struct DraggedStep {
    pub number: usize,
    pub step: Step,
    pub plan: PlanState,
}

#[derive(PartialEq, Eq)]
pub struct Dragging {
    step: StepId,
    over: Option<StepId>,
}

pub enum Landing {
    First,
    After(StepId),
}

impl PlanCard {
    pub fn is_dragged(&self, step: &StepId, cx: &App) -> bool {
        self.dragging(cx)
            .is_some_and(|dragging| dragging.step == *step)
    }

    pub fn dragging(&self, cx: &App) -> Option<&Dragging> {
        self.dragging.as_ref().filter(|_| cx.has_active_drag())
    }

    pub fn landing(&self, steps: &[Step], cx: &App) -> Option<Landing> {
        let dragging = self.dragging(cx)?;
        let over = dragging.over.as_ref()?;
        let Move { after, .. } = order::dropped_on(steps, &dragging.step, over)?;
        Some(after.map_or(Landing::First, Landing::After))
    }

    pub fn dragged_over(
        &mut self,
        target: &StepId,
        event: &DragMoveEvent<DraggedStep>,
        cx: &mut Context<PlanCard>,
    ) {
        let step = event.drag(cx).step.step.clone();
        let is_over = event.bounds.contains(&event.event.position);
        let was_over = self
            .dragging
            .as_ref()
            .filter(|dragging| dragging.step == step)
            .and_then(|dragging| dragging.over.clone());
        let over = if is_over {
            Some(target.clone())
        } else {
            was_over.filter(|over| over != target)
        };
        let dragging = Some(Dragging { step, over });
        if self.dragging != dragging {
            self.dragging = dragging;
            cx.notify();
        }
    }

    pub fn handle(
        &self,
        number: usize,
        step: &Step,
        plan: PlanState,
        cx: &Context<PlanCard>,
    ) -> impl IntoElement {
        let id = format!("handle-{}", step.step.0);
        let selector = id.clone();
        let dragged = DraggedStep {
            number,
            step: step.clone(),
            plan,
        };
        let palette = cx.palette();
        let color = match plan {
            PlanState::Approved => palette.label,
            _ => palette.muted,
        };
        div()
            .id(SharedString::from(id))
            .debug_selector(move || selector)
            .flex_none()
            .cursor_grab()
            .child(grip(size_in(plan), hsla(color)))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
    }
}

fn size_in(plan: PlanState) -> GripSize {
    match plan {
        PlanState::Approved => GripSize::Small,
        _ => GripSize::Medium,
    }
}

pub fn drop_line(cx: &App) -> AnyElement {
    let color = hsla(cx.palette().active);
    div()
        .relative()
        .h_0()
        .debug_selector(|| "drop-line".to_string())
        .child(
            div()
                .absolute()
                .top(px(-1.))
                .left(LINE_INSET)
                .right(LINE_INSET)
                .h(px(2.))
                .rounded_full()
                .bg(color),
        )
        .child(
            div()
                .absolute()
                .top(-DOT / 2.)
                .left(LINE_INSET - DOT / 2.)
                .size(DOT)
                .rounded_full()
                .bg(color),
        )
        .into_any_element()
}

impl Render for DraggedStep {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DraggedStep>) -> impl IntoElement {
        let palette = cx.palette();
        let blue = hsla(palette.tako_blue_text);
        let is_small = self.plan == PlanState::Approved;
        let (height, badge, padding) = if is_small {
            (px(28.), BadgeSize::Small, px(35.))
        } else {
            (px(38.), BadgeSize::Medium, px(28.))
        };
        let number = (!is_small).then(|| {
            div()
                .flex_none()
                .text_role(TextRole::Mono, cx)
                .text_color(blue)
                .child(self.number.to_string())
        });
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(height)
            .max_w(WIDEST_PREVIEW)
            .pl(px(10.))
            .pr(padding)
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.active))
            .bg(hsla(palette.raised))
            .shadow(vec![BoxShadow {
                color: Hsla::black().opacity(palette.shadow_alpha),
                offset: point(px(0.), px(6.)),
                blur_radius: px(16.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child(grip(size_in(self.plan), blue))
            .children(number)
            .child(step_badge(self.step.repo.as_ref(), badge, cx))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::task::step_text(&self.step)),
            )
    }
}
