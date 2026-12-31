use gpui::{
    App, AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    Render, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::loop_file::LoopFields;

use super::models::{known_arms, name_of};
use super::moving::HeldArm;
use super::strip::{Node, NodeLook, node_box};
use super::{LoopCanvas, changes, labels};
use crate::parts::button::text_button;
use crate::parts::raised::lifted;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE: f32 = 15.;
const CHIP: f32 = 26.;

#[derive(Clone)]
pub(super) struct DraggedArm {
    pub held: HeldArm,
    node: Node,
    zoom: f32,
    grabbed_at: Point<Pixels>,
}

impl Render for DraggedArm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DraggedArm>) -> impl IntoElement {
        let look = NodeLook {
            is_picked: true,
            zoom: self.zoom,
        };
        div()
            .pl(self.grabbed_at.x)
            .pt(self.grabbed_at.y)
            .child(lifted(
                node_box(&self.node, look, cx).min_w(px(104. * self.zoom)),
                cx,
            ))
    }
}

pub(super) fn bar(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .m(px(SIDE))
        .px(px(12.))
        .py(px(11.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
}

pub(super) fn can_be_dragged(
    element: Stateful<Div>,
    held: HeldArm,
    node: Node,
    zoom: f32,
    cx: &Context<LoopCanvas>,
) -> Stateful<Div> {
    let canvas = cx.weak_entity();
    let dragged = DraggedArm {
        held,
        node,
        zoom,
        grabbed_at: Point::default(),
    };
    element.on_drag(dragged, move |dragged, grabbed_at, window, cx| {
        canvas
            .update(cx, |canvas, cx| {
                canvas.dragged = Some(dragged.held.clone());
                canvas.moved = None;
                if dragged.held.from.is_some() {
                    canvas.focus.focus(window, cx);
                }
                cx.notify();
            })
            .ok();
        cx.new(|_| DraggedArm {
            grabbed_at,
            ..dragged.clone()
        })
    })
}

impl LoopCanvas {
    pub(super) fn arms_bar(&self, fields: &LoopFields, cx: &Context<LoopCanvas>) -> Option<Div> {
        if self.is_shipped() || !self.shown.is_the_file {
            return None;
        }
        if self.moved.is_some() {
            return self.moved_bar(cx);
        }
        let palette = cx.palette();
        let chips = self.arms_you_can_add(fields).into_iter().map(|arm| {
            let node = self.node_of(&arm, None, fields, cx);
            let held = HeldArm {
                name: arm.clone(),
                from: None,
            };
            let is_dragged = cx.has_active_drag() && self.dragged.as_ref() == Some(&held);
            let color = match is_dragged {
                true => palette.faint,
                false => palette.text,
            };
            let selector = format!("add-{arm}");
            let name = node.name.clone();
            let chip = div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .flex()
                .flex_none()
                .items_center()
                .h(px(CHIP))
                .px(px(10.))
                .rounded(px(6.))
                .bg(hsla(palette.fill))
                .text_color(hsla(color))
                .cursor_grab()
                .child(name);
            can_be_dragged(chip, held, node, 1., cx)
        });
        let dashed = |id: &'static str, text: &'static str| {
            text_button(div().id(id), text, cx)
                .debug_selector(move || id.to_string())
                .flex()
                .flex_none()
                .items_center()
                .h(px(CHIP))
                .px(px(10.))
                .rounded(px(6.))
                .border_1()
                .border_dashed()
                .border_color(hsla(palette.border_strong))
                .child(text)
        };
        let gate = dashed("add-a-gate", labels::PLUS_GATE)
            .text_color(hsla(palette.tako_blue_text))
            .on_click(cx.listener(|canvas, _, window, cx| canvas.add_a_gate(window, cx)));
        let stage = dashed("add-a-stage", labels::PLUS_STAGE)
            .text_color(hsla(palette.text_soft))
            .on_click(cx.listener(|canvas, _, window, cx| canvas.start_a_stage(None, window, cx)));
        let hint = match self.new_stage.as_ref().map(|stage| &stage.arm) {
            Some(None) => labels::A_STAGE_NEEDS_AN_ARM.to_string(),
            Some(Some(HeldArm {
                from: Some(from), ..
            })) => changes::stage_at(fields, *from)
                .map(|stage| labels::still_in(&stage.name))
                .unwrap_or_default(),
            _ => labels::DRAG_AN_ARM.to_string(),
        };
        Some(
            bar(cx)
                .debug_selector(|| "arms-you-can-add".to_string())
                .flex_col()
                .gap(px(9.))
                .text_role(TextRole::Detail, cx)
                .child(
                    div()
                        .text_role(TextRole::Section, cx)
                        .text_color(hsla(palette.muted))
                        .child(hint),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(chips)
                        .child(gate)
                        .child(stage),
                ),
        )
    }

    fn arms_you_can_add(&self, fields: &LoopFields) -> Vec<String> {
        let known = known_arms(&self.arms, self.folder());
        let is_in_the_loop = |arm: &str| {
            let mut stages = fields.stages();
            stages.any(|stage| stage.arms.iter().any(|own| own == arm))
        };
        let mut arms: Vec<&str> = known
            .iter()
            .filter(|arm| arm.fields.replaces.is_none() && !is_in_the_loop(arm.name))
            .map(|arm| arm.name)
            .collect();
        arms.sort_by_key(|arm| name_of(arm, &known));
        arms.into_iter().map(str::to_string).collect()
    }
}
