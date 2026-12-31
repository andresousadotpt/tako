use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, Window,
    div, px,
};
use tako_protocol::loop_change::LoopEdit;
use tako_protocol::loop_file::LoopFields;

use super::arms_bar::bar;
use super::models::{known_arms, model_of, name_of};
use super::{LoopCanvas, Picked, Target, changes, labels};
use crate::arms_page::labels::shown_model;
use crate::labels::undo::UNDO;
use crate::pull_requests::draw::blue_text;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HeldArm {
    pub name: String,
    pub from: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Moved {
    pub part: Picked,
    says: String,
    text_before: Option<String>,
}

#[cfg(test)]
impl Moved {
    pub(super) fn says(&self) -> &str {
        &self.says
    }
}

impl LoopCanvas {
    pub(super) fn held_arm(&self, cx: &Context<LoopCanvas>) -> Option<&HeldArm> {
        let dragged = self.dragged.as_ref().filter(|_| cx.has_active_drag());
        let waits_for_a_name = || self.new_stage.as_ref()?.arm.as_ref();
        dragged.or_else(waits_for_a_name)
    }

    pub(super) fn is_leaving(&self, at: usize, arm: &str, cx: &Context<LoopCanvas>) -> bool {
        let held = self.held_arm(cx);
        held.is_some_and(|held| held.from == Some(at) && held.name == arm)
    }

    pub(super) fn stage_that_goes_away(
        &self,
        fields: &LoopFields,
        cx: &Context<LoopCanvas>,
    ) -> Option<usize> {
        let held = self.held_arm(cx)?;
        let from = held.from?;
        let goes_away = changes::is_the_last_arm(fields, from, &held.name)
            && changes::sends_work_back_to(fields, from).is_none();
        goes_away.then_some(from)
    }

    pub(super) fn can_land(&self, held: &HeldArm, target: Target) -> bool {
        match target {
            Target::NewStage => true,
            Target::Stage(at) => self
                .fields()
                .is_some_and(|fields| changes::add_arm(&fields, at, &held.name).is_some()),
        }
    }

    pub(super) fn must_stay(&mut self, held: &HeldArm) -> bool {
        let why = self.fields().zip(held.from).and_then(|(fields, from)| {
            if !changes::is_the_last_arm(&fields, from, &held.name) {
                return None;
            }
            let sender = changes::sends_work_back_to(&fields, from)?;
            let stage = changes::stage_at(&fields, from)?;
            Some(labels::needs_an_arm(&sender.name, &stage.name))
        });
        let must_stay = why.is_some();
        if must_stay {
            self.refused = why;
        }
        must_stay
    }

    pub(super) fn move_the_arm(
        &mut self,
        held: &HeldArm,
        target: Target,
        new_name: &str,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let (Some(before), Some(from)) = (self.fields(), held.from) else {
            return;
        };
        if !self.can_change(cx) {
            return;
        }
        let moved = match target {
            Target::Stage(to) => changes::move_arm(&before, &held.name, from, to),
            Target::NewStage => changes::move_to_a_new_stage(&before, &held.name, from, new_name),
        };
        let Some((changes, at)) = moved else {
            return;
        };
        self.send(LoopEdit::Changes { changes }, window, cx);
        let says = self
            .fields()
            .and_then(|after| self.says_where_it_is(held, (&before, from), (&after, at), cx));
        self.moved = says.map(|says| Moved {
            part: Picked::Arm {
                at,
                arm: held.name.clone(),
            },
            says,
            text_before: None,
        });
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn says_where_it_is(
        &self,
        held: &HeldArm,
        (before, from): (&LoopFields, usize),
        (after, at): (&LoopFields, usize),
        cx: &Context<LoopCanvas>,
    ) -> Option<String> {
        let known = known_arms(&self.arms, self.folder());
        let old_stage = changes::stage_at(before, from)?;
        let new_stage = changes::stage_at(after, at)?;
        let is_gone = old_stage.arms.len() == 1;
        let old_model = self.model_in(&held.name, before, from, cx);
        let model = self.model_in(&held.name, after, at, cx);
        Some(labels::moved(
            &name_of(&held.name, &known),
            &new_stage.name,
            is_gone.then_some(old_stage.name.as_str()),
            (model != old_model).then_some(model).as_deref(),
        ))
    }

    fn model_in(
        &self,
        arm: &str,
        fields: &LoopFields,
        at: usize,
        cx: &Context<LoopCanvas>,
    ) -> String {
        let known = known_arms(&self.arms, self.folder());
        let own = known.iter().find(|own| own.name == arm);
        let own = own.and_then(|own| own.fields.model.as_ref());
        let used = model_of(own, changes::stage_at(fields, at), fields);
        let connection = self.connection.read(cx);
        shown_model(used, connection.your_model(), connection.agents()).model
    }

    pub(super) fn remember_the_text_before(&mut self, saved: &LoopEdit) {
        let is_the_move = matches!(saved, LoopEdit::Changes { .. }) && self.waiting.is_empty();
        if let (true, Some(moved), Some(text)) = (is_the_move, &mut self.moved, &self.text) {
            moved.text_before = Some(text.text.clone());
        }
    }

    pub(super) fn undo_the_move(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let before = self.moved.as_ref().and_then(|own| own.text_before.clone());
        let Some(text) = before.filter(|_| self.can_change(cx)) else {
            return;
        };
        let undo = LoopEdit::Text { text };
        self.picked = None;
        self.undo = Some(undo.clone());
        self.send(undo, window, cx);
        self.light_up(cx);
    }

    pub(super) fn moved_bar(&self, cx: &Context<LoopCanvas>) -> Option<Div> {
        let moved = self.moved.as_ref()?;
        let palette = cx.palette();
        let undo = moved.text_before.is_some().then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(blue_text("undo-the-move", UNDO, cx).on_click(
                    cx.listener(|canvas, _, window, cx| canvas.undo_the_move(window, cx)),
                ))
                .child(
                    div()
                        .text_color(hsla(palette.muted))
                        .child(labels::UNDO_KEYS),
                )
        });
        Some(
            bar(cx)
                .debug_selector(|| "the-arm-moved".to_string())
                .items_center()
                .justify_between()
                .gap(px(12.))
                .text_role(TextRole::Detail, cx)
                .child(
                    div()
                        .min_w_0()
                        .text_color(hsla(palette.muted))
                        .child(moved.says.clone()),
                )
                .children(undo),
        )
    }

    pub(super) fn is_lit(&self, part: &Picked) -> bool {
        self.lit_part() == Some(part)
    }

    pub(super) fn lit_part(&self) -> Option<&Picked> {
        let moved = || self.moved.as_ref().map(|moved| &moved.part);
        self.picked.as_ref().or_else(moved)
    }
}
