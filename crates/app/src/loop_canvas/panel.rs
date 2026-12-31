use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::Textarea;
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopEntry, LoopFields, LoopStage};
use tako_protocol::model::ModelSource;

use super::models::{known_arms, model_of, name_of};
use super::view::Drawing;
use super::{CanvasEvent, LoopCanvas, MenuOf, Picked, changes, labels};
use crate::arms_page::labels::shown_model;
use crate::labels::task::capitalized;
use crate::model_picker::{self, InAFile, ModelPicks, Picker};
use crate::parts::dropdown::{dropdown, dropdown_you_cant_open};
use crate::parts::menu::{opens_a_menu, under_the_control};
use crate::parts::model_cell::model_cell;
use crate::parts::raised::raised;
use crate::pull_requests::draw::blue_text;
use crate::theme::off_field::off_field;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub(super) const FEWEST_LINES: usize = 2;
pub(super) const MOST_LINES: usize = 6;
pub(super) const FIELD_WIDTH: f32 = 200.;
const WIDTH: f32 = 298.;
const SIDE: f32 = 16.;
const FROM_THE_EDGE: f32 = 16.;
const STAGE_HEIGHT: f32 = 330.;
const ARM_HEIGHT: f32 = 254.;
const GATE_HEIGHT: f32 = 210.;

impl LoopCanvas {
    pub(super) fn panel(
        &self,
        drawing: &Drawing,
        left: f32,
        top: f32,
        cx: &Context<LoopCanvas>,
    ) -> Option<Div> {
        let picked = self.picked.as_ref()?;
        let entry = drawing.fields.entries.get(picked.at())?;
        let (title, inside) = match (picked, entry) {
            (Picked::Arm { arm, .. }, LoopEntry::Stage(stage)) => {
                let known = known_arms(&self.arms, self.folder());
                (
                    name_of(arm, &known),
                    self.arm_panel(arm, stage, &drawing.fields, cx),
                )
            }
            (Picked::Entry { at }, LoopEntry::Stage(stage)) => (
                capitalized(&tako_terminal::visible(&stage.name)),
                self.stage_panel(*at, stage, &drawing.fields, cx),
            ),
            (_, LoopEntry::PlanGate) => (labels::YOUR_TURN.to_string(), self.plan_gate_panel(cx)),
            (_, LoopEntry::CheckGate { .. }) => {
                (labels::YOUR_TURN.to_string(), self.gate_panel(cx))
            }
        };
        let palette = cx.palette();
        let panel = raised(9., cx)
            .debug_selector(|| "loop-panel".to_string())
            .occlude()
            .absolute()
            .bottom(px(FROM_THE_EDGE))
            .w(px(WIDTH))
            .flex_col()
            .gap(px(12.))
            .p(px(SIDE))
            .child(
                div()
                    .text_role(TextRole::Heading, cx)
                    .text_color(hsla(palette.text))
                    .child(title),
            )
            .children(inside);
        Some(match self.is_in_its_way(drawing, left, top) {
            true => panel.left(px(FROM_THE_EDGE)),
            false => panel.right(px(FROM_THE_EDGE)),
        })
    }

    fn is_in_its_way(&self, drawing: &Drawing, left: f32, top: f32) -> bool {
        let Some(picked) = &self.picked else {
            return false;
        };
        let mut placed = drawing.layout.placed.iter();
        let Some(own) = placed.find(|own| own.at == picked.at()) else {
            return false;
        };
        let (width, height) = (f32::from(self.area.width), f32::from(self.area.height));
        let own_height = match picked {
            Picked::Arm { .. } => ARM_HEIGHT,
            Picked::Entry { at } if changes::stage_at(&drawing.fields, *at).is_some() => {
                STAGE_HEIGHT
            }
            Picked::Entry { .. } => GATE_HEIGHT,
        };
        let is_low = top + own.rect.bottom() * drawing.zoom > height - own_height - FROM_THE_EDGE;
        let is_right = left + own.rect.right() * drawing.zoom > width - WIDTH - FROM_THE_EDGE;
        is_low && is_right
    }

    fn arm_panel(
        &self,
        arm: &str,
        stage: &LoopStage,
        fields: &LoopFields,
        cx: &Context<LoopCanvas>,
    ) -> Vec<AnyElement> {
        let palette = cx.palette();
        let known = known_arms(&self.arms, self.folder());
        let own = known.iter().find(|own| own.name == arm);
        let own = own.and_then(|own| own.fields.model.as_ref());
        let connection = self.connection.read(cx);
        let used = model_of(own, Some(stage), fields);
        let shown = shown_model(used, connection.your_model(), connection.agents());
        let runs_on = div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(labels::RUNS_ON)
            .child(model_cell(shown.model, shown.source, cx));
        let stage_name = capitalized(&tako_terminal::visible(&stage.name));
        let in_stage = self.menu_row(MenuOf::StageOfTheArm, stage_name, cx);
        let asked = model_of(None, Some(stage), fields).filter(|_| own.is_some());
        let why = asked.map(|(model, source): (_, ModelSource)| {
            div()
                .text_role(TextRole::Detail, cx)
                .line_height(px(17.))
                .text_color(hsla(palette.text_soft))
                .child(labels::asks_for(
                    source,
                    &stage.name,
                    &self.full_model(model, cx),
                ))
                .child(labels::THE_ARM_WINS)
        });
        let opened = CanvasEvent::OpenTheArm {
            name: arm.to_string(),
            folder: self.folder().map(std::path::Path::to_path_buf),
        };
        let has_a_file = self
            .arms
            .files
            .iter()
            .any(|file| file.name == arm && file.place != DefinitionPlace::Shipped);
        let open = has_a_file.then(|| {
            blue_text("open-the-arms-file", labels::OPEN_THE_ARMS_FILE, cx).on_click(cx.listener(
                move |_, _, _, cx| {
                    cx.emit(opened.clone());
                },
            ))
        });
        let foot = self.foot(open.map(IntoElement::into_any_element), cx);
        [Some(in_stage), Some(runs_on), why, foot]
            .into_iter()
            .flatten()
            .map(IntoElement::into_any_element)
            .collect()
    }

    fn foot(&self, left: Option<AnyElement>, cx: &Context<LoopCanvas>) -> Option<Div> {
        let palette = cx.palette();
        let remove = self.can_change(cx).then(|| {
            blue_text("remove-from-the-loop", labels::REMOVE, cx)
                .text_color(hsla(palette.error))
                .on_click(cx.listener(|canvas, _, window, cx| {
                    canvas.remove_the_picked(window, cx);
                }))
        });
        (left.is_some() || remove.is_some()).then(|| {
            div()
                .flex()
                .items_center()
                .pt(px(11.))
                .border_t_1()
                .border_color(hsla(palette.border))
                .children(left)
                .child(div().flex_1())
                .children(remove)
        })
    }

    fn stage_panel(
        &self,
        at: usize,
        stage: &LoopStage,
        fields: &LoopFields,
        cx: &Context<LoopCanvas>,
    ) -> Vec<AnyElement> {
        let back = stage.on_fail.as_ref();
        let can_go_back = back.is_some() || !changes::stages_before(fields, at).is_empty();
        let if_it_fails = back.map_or(labels::GO_ON.to_string(), |back| {
            labels::back_to(&back.stage)
        });
        let rows = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(row(labels::MODEL, self.stages_model(stage, fields, cx), cx))
            .child(self.menu_row(MenuOf::Runs, labels::runs(stage.runs).to_string(), cx))
            .when(can_go_back, |rows| {
                rows.child(self.menu_row(MenuOf::IfItFails, if_it_fails, cx))
            })
            .children(
                back.map(|back| self.menu_row(MenuOf::AtMost, labels::times(back.most_times), cx)),
            );
        let words = self.words_field(labels::WHAT_ITS_ARMS_DO, cx);
        let moves = self.can_change(cx).then(|| {
            let part = |id: &'static str, text: &'static str, is_before: bool| {
                changes::move_one_place(fields, at, is_before).map(|_| {
                    blue_text(id, text, cx).on_click(cx.listener(move |canvas, _, window, cx| {
                        canvas.move_the_picked(is_before, window, cx);
                    }))
                })
            };
            div()
                .flex()
                .gap(px(16.))
                .children(part("move-back", labels::MOVE_BACK, true))
                .children(part("move-on", labels::MOVE_ON, false))
                .into_any_element()
        });
        [Some(rows), words, self.foot(moves, cx)]
            .into_iter()
            .flatten()
            .map(IntoElement::into_any_element)
            .collect()
    }

    fn stages_model(
        &self,
        stage: &LoopStage,
        fields: &LoopFields,
        cx: &Context<LoopCanvas>,
    ) -> AnyElement {
        let connection = self.connection.read(cx);
        let own = stage.model.as_ref();
        let used = own.or(fields.model.as_ref()).or(connection.your_model());
        let agent = used.and_then(|model| model.agent.as_deref());
        let mut picker = Picker::of(own, used, agent, connection.agents(), &[]);
        if own.is_none() {
            picker.label = labels::SAME_AS_THE_LOOP.to_string();
        }
        picker.is_off = !self.can_change(cx);
        let picks = ModelPicks::new(cx.entity(), |_, _| {}, LoopCanvas::set_the_stages_model);
        model_picker::render_in_a_file(
            picker,
            InAFile {
                id: "the-stages-model",
                note: labels::PICKS_THE_MODEL,
                clear: labels::SAME_AS_THE_LOOP,
                width: Some(FIELD_WIDTH),
            },
            picks,
            cx,
        )
    }

    fn menu_row(&self, of: MenuOf, value: String, cx: &Context<LoopCanvas>) -> Div {
        let (id, name) = match of {
            MenuOf::Runs => ("stage-runs", labels::RUNS),
            MenuOf::IfItFails => ("stage-if-it-fails", labels::IF_IT_FAILS),
            MenuOf::AtMost => ("stage-at-most", labels::AT_MOST),
            MenuOf::StageOfTheArm => ("stage-of-the-arm", labels::STAGE),
        };
        let menu = self.menu.as_ref().filter(|menu| menu.of == of);
        let field = if self.can_change(cx) {
            opens_a_menu(
                dropdown(id, value, cx),
                menu.is_some(),
                cx.listener(move |canvas, _, window, cx| canvas.open_menu(of, window, cx)),
                cx.listener(|canvas, _, window, cx| canvas.close_the_menu(window, cx)),
            )
        } else {
            dropdown_you_cant_open(id, value, cx)
        };
        let field = div()
            .relative()
            .child(
                field
                    .debug_selector(move || id.to_string())
                    .w(px(FIELD_WIDTH))
                    .justify_between(),
            )
            .children(menu.map(|menu| under_the_control(menu.view.clone(), Anchor::TopRight)));
        row(name, field.into_any_element(), cx)
    }

    fn words_field(&self, name: &'static str, cx: &Context<LoopCanvas>) -> Option<Div> {
        let palette = cx.palette();
        let words = self.words.as_ref()?;
        let is_off = !self.can_change(cx);
        let field = Textarea::new(&words.field)
            .small()
            .disabled(is_off)
            .text_role(TextRole::Detail, cx);
        let field = off_field(field, is_off, cx);
        Some(
            div()
                .debug_selector(|| "words-of-the-loop".to_string())
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(palette.muted))
                        .child(name),
                )
                .child(field),
        )
    }

    fn gate_panel(&self, cx: &Context<LoopCanvas>) -> Vec<AnyElement> {
        let words = self.words_field(labels::WHAT_YOU_DO_THERE, cx);
        [words, self.foot(None, cx)]
            .into_iter()
            .flatten()
            .map(IntoElement::into_any_element)
            .collect()
    }

    fn plan_gate_panel(&self, cx: &Context<LoopCanvas>) -> Vec<AnyElement> {
        let text = div()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().text_soft))
            .child(labels::GO_ON_THE_PLAN);
        [Some(text), self.foot(None, cx)]
            .into_iter()
            .flatten()
            .map(IntoElement::into_any_element)
            .collect()
    }
}

fn row(name: &'static str, field: AnyElement, cx: &Context<LoopCanvas>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(name),
        )
        .child(field)
}
