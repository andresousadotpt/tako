use gpui::{
    AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::loop_file::LoopFields;

use super::models::{known_arms, name_of};
use super::strip::{Node, NodeLook, node_box};
use super::{LoopCanvas, labels};
use crate::parts::button::text_button;
use crate::parts::raised::lifted;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE: f32 = 15.;
const CHIP: f32 = 26.;

#[derive(Clone)]
pub(super) struct DraggedArm {
    pub name: String,
    shown_name: String,
    model: String,
    grabbed_at: Point<Pixels>,
}

impl Render for DraggedArm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DraggedArm>) -> impl IntoElement {
        let node = Node {
            name: self.shown_name.clone(),
            model: self.model.clone(),
        };
        let look = NodeLook {
            is_picked: true,
            zoom: 1.,
        };
        div()
            .pl(self.grabbed_at.x)
            .pt(self.grabbed_at.y)
            .child(lifted(node_box(&node, look, cx).w(px(104.)), cx))
    }
}

impl LoopCanvas {
    pub(super) fn arms_bar(&self, fields: &LoopFields, cx: &Context<LoopCanvas>) -> Option<Div> {
        if self.is_shipped() || !self.shown.is_the_file {
            return None;
        }
        let palette = cx.palette();
        let chips = self.arms_you_can_add(fields).into_iter().map(|arm| {
            let node = self.node_of(&arm, None, fields, cx);
            let dragged = DraggedArm {
                name: arm.clone(),
                shown_name: node.name.clone(),
                model: node.model,
                grabbed_at: Point::default(),
            };
            let is_dragged = cx.has_active_drag() && self.dragged.as_ref() == Some(&arm);
            let color = match is_dragged {
                true => palette.faint,
                false => palette.text,
            };
            let canvas = cx.weak_entity();
            let selector = format!("add-{arm}");
            div()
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
                .child(node.name)
                .on_drag(dragged, move |dragged, grabbed_at, _, cx| {
                    canvas
                        .update(cx, |canvas, _| canvas.dragged = Some(dragged.name.clone()))
                        .ok();
                    cx.new(|_| DraggedArm {
                        grabbed_at,
                        ..dragged.clone()
                    })
                })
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
        let hint = match &self.new_stage {
            Some(stage) if stage.arm.is_none() => labels::A_STAGE_NEEDS_AN_ARM,
            _ => labels::DRAG_AN_ARM,
        };
        Some(
            div()
                .debug_selector(|| "arms-you-can-add".to_string())
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(9.))
                .m(px(SIDE))
                .px(px(12.))
                .py(px(11.))
                .rounded(px(8.))
                .border_1()
                .border_color(hsla(palette.border))
                .bg(hsla(palette.background))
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
