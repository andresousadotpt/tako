use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, DragMoveEvent, InteractiveElement,
    IntoElement, ParentElement, PathBuilder, Pixels, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px,
};
use gpui_component::Sizable;
use gpui_component::input::Input;
use tako_protocol::loop_file::{LoopEntry, LoopFields, LoopStage};
use tako_protocol::model::ModelSetting;

use super::arms_bar::{DraggedArm, can_be_dragged};
use super::layout::{
    ARROW, FOOT_LINE, NODE_GAP, NODE_HEIGHT, NODE_SIDE, Rect, STAGE_HEAD, Size, WayBack,
};
use super::models::{known_arms, model_of, name_of, short_model};
use super::moving::HeldArm;
use super::view::{Drawing, one_line, scaled};
use super::{LoopCanvas, Picked, Target, labels};
use crate::arms_page::labels::shown_model;
use crate::parts::button::is_a_stop_for_tab;
use crate::text_width::text_width;
use crate::theme::palette::Color;
use crate::theme::type_scale::TextRole;
use crate::theme::{TakoTheme, hsla};

pub(super) const EMPTY: Size = Size {
    width: 120.,
    height: 84.,
};
pub(super) const NAMING: Size = Size {
    width: 150.,
    height: 84.,
};
const NODE_PADDING: f32 = 10.;
const SPARE: f32 = 8.;
const LINE: f32 = 1.4;
const HEAD: f32 = 4.;
const LINE_START: f32 = 5.;
const LINE_LENGTH: f32 = ARROW - 2. * LINE_START;

#[derive(Clone)]
pub(super) struct Node {
    pub name: String,
    pub model: String,
}

pub(super) struct NodeLook {
    pub is_picked: bool,
    pub zoom: f32,
}

impl LoopCanvas {
    pub(super) fn node_of(
        &self,
        arm: &str,
        stage: Option<&LoopStage>,
        fields: &LoopFields,
        cx: &Context<LoopCanvas>,
    ) -> Node {
        let known = known_arms(&self.arms, self.folder());
        let connection = self.connection.read(cx);
        let own = known.iter().find(|own| own.name == arm);
        let own = own.and_then(|own| own.fields.model.as_ref());
        let model = model_of(own, stage, fields).map(|(model, _)| model);
        let model: Option<&ModelSetting> = model.or(connection.your_model());
        Node {
            name: name_of(arm, &known),
            model: short_model(model, connection.agents()),
        }
    }

    pub(super) fn width_of(
        &self,
        stage: &LoopStage,
        fields: &LoopFields,
        window: &Window,
        cx: &Context<LoopCanvas>,
    ) -> f32 {
        let widths = stage.arms.iter().map(|arm| {
            let node = self.node_of(arm, Some(stage), fields, cx);
            let name = text_width(&node.name, TextRole::Label, window, cx);
            name.max(text_width(&node.model, TextRole::Small, window, cx))
        });
        widths.fold(0., f32::max) + 2. * (NODE_SIDE + NODE_PADDING) + SPARE
    }

    pub(super) fn strip(
        &self,
        drawing: &Drawing,
        window: &Window,
        cx: &Context<LoopCanvas>,
    ) -> Div {
        let Drawing {
            fields,
            layout,
            zoom,
        } = drawing;
        let zoom = *zoom;
        let entries = layout
            .placed
            .iter()
            .map(|placed| match &fields.entries[placed.at] {
                LoopEntry::Stage(stage) => self.stage(placed.at, stage, placed.rect, drawing, cx),
                LoopEntry::PlanGate => {
                    self.gate(placed.at, labels::APPROVE_PLAN, placed.rect, zoom, cx)
                }
                LoopEntry::CheckGate { .. } => {
                    self.gate(placed.at, labels::YOU_CHECK, placed.rect, zoom, cx)
                }
            });
        let rects = layout.placed.iter().map(|placed| placed.rect);
        let rects: Vec<Rect> = rects
            .chain(layout.last.filter(|_| self.new_stage.is_some()))
            .collect();
        let arrows = rects
            .windows(2)
            .map(|pair| arrow(pair[0].right(), layout.middle, zoom, cx.palette().faint));
        let ways = layout
            .ways_back
            .iter()
            .filter_map(|way| self.way_back(way, fields, zoom, window, cx));
        div()
            .debug_selector(|| "loop-strip".to_string())
            .relative()
            .w(px(layout.width * zoom))
            .h(px(layout.height * zoom))
            .children(arrows)
            .children(ways)
            .children(entries)
            .children(layout.last.map(|rect| self.last_box(rect, zoom, cx)))
    }

    fn stage(
        &self,
        at: usize,
        stage: &LoopStage,
        rect: Rect,
        drawing: &Drawing,
        cx: &Context<LoopCanvas>,
    ) -> AnyElement {
        let zoom = drawing.zoom;
        let is_lit = self.is_picked(&Picked::Entry { at }) || self.over == Some(Target::Stage(at));
        let nodes = stage.arms.iter().map(|arm| {
            let node = self.node_of(arm, Some(stage), &drawing.fields, cx);
            if self.is_leaving(at, arm, cx) {
                return open_place(&node.name, zoom, cx).into_any_element();
            }
            let picked = Picked::Arm {
                at,
                arm: arm.clone(),
            };
            let look = NodeLook {
                is_picked: self.is_lit(&picked),
                zoom,
            };
            let selector = format!("node-{arm}");
            let shown = node_box(&node, look, cx).id(SharedString::from(selector.clone()));
            let shown = is_a_stop_for_tab(shown)
                .debug_selector(move || selector)
                .cursor_pointer()
                .on_click(cx.listener(move |canvas, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    canvas.pick(Some(picked.clone()), window, cx);
                }));
            let held = HeldArm {
                name: arm.clone(),
                from: Some(at),
            };
            match self.can_change(cx) {
                true => can_be_dragged(shown, held, node, zoom, cx).into_any_element(),
                false => shown.into_any_element(),
            }
        });
        let goes_away = self.stage_that_goes_away(&drawing.fields, cx) == Some(at);
        let goes_away = goes_away.then(|| {
            scaled(one_line(labels::STAGE_GOES_AWAY), TextRole::Small, zoom, cx)
                .debug_selector(|| "stage-goes-away".to_string())
                .h(px(FOOT_LINE * zoom))
                .text_color(hsla(cx.palette().soon))
        });
        let selector = format!("stage-{}", stage.name);
        let feet = self.feet(stage, cx);
        let palette = cx.palette();
        self.dashed_box(selector, rect, zoom, is_lit, cx)
            .cursor_pointer()
            .on_click(cx.listener(move |canvas, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                canvas.pick(Some(Picked::Entry { at }), window, cx);
            }))
            .child(stage_name(&stage.name, is_lit, zoom, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(NODE_GAP * zoom))
                    .children(nodes),
            )
            .child(
                div()
                    .pt(px(5. * zoom))
                    .children(feet.into_iter().map(|foot| {
                        scaled(one_line(foot), TextRole::Small, zoom, cx)
                            .h(px(FOOT_LINE * zoom))
                            .text_color(hsla(palette.muted))
                    }))
                    .children(goes_away),
            )
            .map(|stage| self.takes_an_arm(stage, Target::Stage(at), cx))
            .into_any_element()
    }

    fn feet(&self, stage: &LoopStage, cx: &Context<LoopCanvas>) -> Vec<String> {
        let runs = labels::foot_runs(stage.runs).map(str::to_string);
        let model = stage
            .model
            .as_ref()
            .map(|model| labels::of_the_stage(&self.full_model(model, cx)));
        runs.into_iter().chain(model).collect()
    }

    pub(super) fn full_model(&self, model: &ModelSetting, cx: &Context<LoopCanvas>) -> String {
        let connection = self.connection.read(cx);
        let source = tako_protocol::model::ModelSource::LoopStage;
        let own = Some((model, source));
        shown_model(own, connection.your_model(), connection.agents()).model
    }

    fn takes_an_arm(
        &self,
        element: Stateful<Div>,
        target: Target,
        cx: &Context<LoopCanvas>,
    ) -> Stateful<Div> {
        if !self.can_change(cx) {
            return element;
        }
        element
            .on_drag_move(
                cx.listener(move |canvas, event: &DragMoveEvent<DraggedArm>, _, cx| {
                    let can_land = canvas.can_land(&event.drag(cx).held, target);
                    let is_over = can_land && event.bounds.contains(&event.event.position);
                    let over = match (is_over, canvas.over) {
                        (true, _) => Some(target),
                        (false, over) => over.filter(|over| *over != target),
                    };
                    if over != canvas.over {
                        canvas.over = over;
                        cx.notify();
                    }
                }),
            )
            .on_drop(cx.listener(move |canvas, arm: &DraggedArm, window, cx| {
                canvas.drop_an_arm(&arm.held, target, window, cx);
            }))
    }

    fn dashed_box(
        &self,
        selector: String,
        rect: Rect,
        zoom: f32,
        is_lit: bool,
        cx: &Context<LoopCanvas>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let edge = match is_lit {
            true => palette.active,
            false => palette.border_strong,
        };
        placed(rect, zoom)
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .px(px((NODE_SIDE - 1.) * zoom))
            .rounded(px(8. * zoom))
            .border_1()
            .border_dashed()
            .border_color(hsla(edge))
            .when(is_lit, |stage| stage.bg(hsla(palette.ice)))
    }

    fn gate(
        &self,
        at: usize,
        name: &'static str,
        rect: Rect,
        zoom: f32,
        cx: &Context<LoopCanvas>,
    ) -> AnyElement {
        let palette = cx.palette();
        let selector = format!("gate-{at}");
        let is_picked = self.is_picked(&Picked::Entry { at });
        let circle = is_a_stop_for_tab(div().id(SharedString::from(selector.clone())))
            .debug_selector(move || selector)
            .flex()
            .items_center()
            .justify_center()
            .size(px(rect.width * zoom))
            .rounded_full()
            .border_1()
            .when(is_picked, |circle| circle.border_2())
            .border_color(hsla(palette.active))
            .bg(hsla(palette.ice))
            .text_color(hsla(palette.tako_blue_text))
            .cursor_pointer()
            .child(labels::YOU)
            .on_click(cx.listener(move |canvas, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                canvas.pick(Some(Picked::Entry { at }), window, cx);
            }));
        let under = div()
            .absolute()
            .top(px((rect.height + 6.) * zoom))
            .left(px(-20. * zoom))
            .right(px(-20. * zoom))
            .flex()
            .justify_center()
            .whitespace_nowrap()
            .text_color(hsla(palette.muted))
            .child(name);
        placed(rect, zoom)
            .child(scaled(circle, TextRole::Button, zoom, cx))
            .child(scaled(under, TextRole::Small, zoom, cx))
            .into_any_element()
    }

    fn last_box(&self, rect: Rect, zoom: f32, cx: &Context<LoopCanvas>) -> AnyElement {
        let palette = cx.palette();
        let is_lit = self.new_stage.is_some() || self.over == Some(Target::NewStage);
        let empty = self.dashed_box("new-stage".to_string(), rect, zoom, is_lit, cx);
        let empty = self.takes_an_arm(empty, Target::NewStage, cx);
        let Some(stage) = &self.new_stage else {
            return scaled(empty, TextRole::Detail, zoom, cx)
                .flex()
                .items_center()
                .justify_center()
                .text_color(hsla(palette.muted))
                .child(labels::NEW_STAGE)
                .into_any_element();
        };
        let under = match &stage.arm {
            Some(HeldArm { from: Some(_), .. }) => labels::PRESS_ENTER_TO_MOVE.to_string(),
            Some(HeldArm { name, from: None }) => {
                let known = known_arms(&self.arms, self.folder());
                labels::press_enter(&name_of(name, &known))
            }
            None => labels::THEN_DRAG_AN_ARM.to_string(),
        };
        let field = Input::new(&stage.name).small().px(px(8. * zoom));
        let field = scaled(field, TextRole::Detail, zoom, cx);
        empty
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(stage_name(labels::NAME_OF_THE_STAGE, true, zoom, cx))
            .child(Styled::h(field, px(28. * zoom)))
            .child(
                scaled(one_line(under), TextRole::Small, zoom, cx)
                    .pt(px(6. * zoom))
                    .text_color(hsla(palette.muted)),
            )
            .into_any_element()
    }

    fn way_back(
        &self,
        way: &WayBack,
        fields: &LoopFields,
        zoom: f32,
        window: &Window,
        cx: &Context<LoopCanvas>,
    ) -> Option<Div> {
        let palette = cx.palette();
        let LoopEntry::Stage(stage) = fields.entries.get(way.at)? else {
            return None;
        };
        let back = stage.on_fail.as_ref()?;
        let to = fields.stages().find(|own| own.name == back.stage)?;
        let known = known_arms(&self.arms, self.folder());
        let to = match to.arms.as_slice() {
            [arm] => name_of(arm, &known),
            _ => back.stage.clone(),
        };
        let text = labels::way_back(&stage.name, &to, back.most_times);
        let wide = text_width(&text, TextRole::Detail, window, cx);
        let middle = (way.from + way.to) / 2.;
        let left = middle.min(way.from.max(way.to) - 1.) - wide / 2.;
        let edge = hsla(palette.soon);
        let line = || div().absolute().border_dashed().border_color(edge);
        let tip_height = 8.;
        let up = line()
            .left(px(way.to * zoom))
            .top(px((way.to_top + tip_height) * zoom))
            .h(px((way.bottom - way.to_top - tip_height) * zoom))
            .border_l_1();
        let down = line()
            .left(px(way.from * zoom))
            .top(px(way.from_top * zoom))
            .h(px((way.bottom - way.from_top) * zoom))
            .border_l_1();
        let across = line()
            .left(px(way.to.min(way.from) * zoom))
            .top(px(way.bottom * zoom))
            .w(px((way.from - way.to).abs() * zoom))
            .border_t_1();
        let label = div()
            .absolute()
            .left(px(left.max(0.) * zoom))
            .top(px((way.bottom + 7.) * zoom))
            .whitespace_nowrap()
            .text_color(edge)
            .child(text);
        Some(
            div()
                .debug_selector(|| "way-back".to_string())
                .absolute()
                .size_full()
                .child(up)
                .child(down)
                .child(across)
                .child(tip(way.to, way.to_top + 1., zoom, palette.soon))
                .child(scaled(label, TextRole::Detail, zoom, cx)),
        )
    }
}

pub(super) fn node_box(node: &Node, look: NodeLook, cx: &App) -> Div {
    let palette = cx.palette();
    let zoom = look.zoom;
    let (edge, model) = match look.is_picked {
        true => (palette.active, palette.tako_blue_text),
        false => (palette.border, palette.muted),
    };
    div()
        .flex()
        .flex_col()
        .flex_none()
        .justify_center()
        .gap(px(2. * zoom))
        .h(px(NODE_HEIGHT * zoom))
        .px(px(NODE_PADDING * zoom))
        .rounded(px(7. * zoom))
        .border_1()
        .when(look.is_picked, |node| node.border_2())
        .border_color(hsla(edge))
        .bg(hsla(palette.raised))
        .child(
            scaled(one_line(node.name.clone()), TextRole::Label, zoom, cx)
                .text_color(hsla(palette.text)),
        )
        .child(
            scaled(one_line(node.model.clone()), TextRole::Small, zoom, cx).text_color(hsla(model)),
        )
}

fn open_place(name: &str, zoom: f32, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "open-place".to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(px(NODE_HEIGHT * zoom))
        .px(px(NODE_PADDING * zoom))
        .rounded(px(7. * zoom))
        .border_1()
        .border_dashed()
        .border_color(hsla(palette.border_strong))
        .child(
            scaled(one_line(name.to_string()), TextRole::Label, zoom, cx)
                .text_color(hsla(palette.faint)),
        )
}

fn stage_name(name: &str, is_lit: bool, zoom: f32, cx: &App) -> Div {
    let palette = cx.palette();
    let color = match is_lit {
        true => palette.tako_blue_text,
        false => palette.muted,
    };
    let name = tako_terminal::visible(name).to_uppercase();
    scaled(one_line(name), TextRole::Section, zoom, cx)
        .h(px((STAGE_HEAD - 1.) * zoom))
        .pt(px(8. * zoom))
        .text_color(hsla(color))
}

fn placed(rect: Rect, zoom: f32) -> Div {
    div()
        .absolute()
        .left(px(rect.x * zoom))
        .top(px(rect.y * zoom))
        .w(px(rect.width * zoom))
        .h(px(rect.height * zoom))
}

fn arrow(from: f32, middle: f32, zoom: f32, color: Color) -> Div {
    let drawing = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let (left, right) = (bounds.left(), bounds.right());
            let middle = bounds.center().y;
            let head = px(HEAD * zoom);
            let mut path = PathBuilder::stroke(px(LINE));
            path.move_to(point(left, middle));
            path.line_to(point(right, middle));
            path.move_to(point(right - head, middle - head));
            path.line_to(point(right, middle));
            path.line_to(point(right - head, middle + head));
            if let Ok(path) = path.build() {
                window.paint_path(path, hsla(color));
            }
        },
    )
    .size_full();
    let start = from + LINE_START;
    div()
        .absolute()
        .left(px(start * zoom))
        .top(px((middle - 2. * HEAD) * zoom))
        .w(px(LINE_LENGTH * zoom))
        .h(px(4. * HEAD * zoom))
        .child(drawing)
}

fn tip(x: f32, y: f32, zoom: f32, color: Color) -> Div {
    let half = 4.5;
    let drawing = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let mut path = PathBuilder::fill();
            path.move_to(point(bounds.center().x, bounds.top()));
            path.line_to(point(bounds.right(), bounds.bottom()));
            path.line_to(point(bounds.left(), bounds.bottom()));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, hsla(color));
            }
        },
    )
    .size_full();
    div()
        .absolute()
        .left(px((x - half) * zoom))
        .top(px(y * zoom))
        .w(px(2. * half * zoom))
        .h(px(8. * zoom))
        .child(drawing)
}
