use gpui::{AppContext, Context, Window};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::loop_change::LoopChange;
use tako_protocol::model::ModelSetting;

use super::{LoopCanvas, NewStage, Picked, Target, changes};

impl LoopCanvas {
    pub(super) fn remove_the_picked(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let (Some(fields), Some(picked)) = (self.fields(), self.picked.clone()) else {
            return;
        };
        let change = match &picked {
            Picked::Arm { at, arm } => changes::remove_arm(&fields, *at, arm),
            Picked::Entry { at } => Some(LoopChange::Remove { at: *at }),
        };
        self.words = None;
        self.picked = None;
        if let Some(change) = change {
            self.change(change, window, cx);
        }
        self.light_up(cx);
        cx.notify();
    }

    pub(super) fn move_the_picked(
        &mut self,
        is_before: bool,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.save_the_words(window, cx);
        let (Some(fields), Some(Picked::Entry { at })) = (self.fields(), self.picked.clone())
        else {
            return;
        };
        if let Some(change) = changes::move_one_place(&fields, at, is_before)
            && let LoopChange::Move { to, .. } = change
        {
            self.words = None;
            self.picked = Some(Picked::Entry { at: to });
            self.change(change, window, cx);
        }
    }

    pub(super) fn add_a_gate(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let Some(fields) = self.fields().filter(|_| self.can_change(cx)) else {
            return;
        };
        let change = changes::new_gate(&fields);
        let at = match &change {
            LoopChange::Add { at, .. } => *at,
            _ => return,
        };
        self.change(change, window, cx);
        self.pick(Some(Picked::Entry { at }), window, cx);
    }

    pub(super) fn start_a_stage(
        &mut self,
        arm: Option<String>,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        if !self.can_change(cx) {
            return;
        }
        self.pick(None, window, cx);
        let name = arm.clone().unwrap_or_default();
        let field = cx.new(|cx| InputState::new(window, cx).default_value(name));
        field.update(cx, |field, cx| field.focus(window, cx));
        let events = cx.subscribe_in(&field, window, |canvas, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => canvas.add_the_stage(window, cx),
            _ => cx.notify(),
        });
        self.new_stage = Some(NewStage {
            name: field,
            arm,
            _events: events,
        });
        cx.notify();
    }

    pub(super) fn add_the_stage(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let Some(fields) = self.fields().filter(|_| self.can_change(cx)) else {
            return;
        };
        let Some(stage) = &self.new_stage else {
            return;
        };
        let name = stage.name.read(cx).value().trim().to_string();
        let Some(arm) = stage.arm.clone().filter(|_| !name.is_empty()) else {
            return;
        };
        self.new_stage = None;
        let change = changes::new_stage(&fields, &name, &arm);
        self.change(change, window, cx);
        self.focus.focus(window, cx);
    }

    pub(super) fn drop_an_arm(
        &mut self,
        arm: &str,
        target: Target,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.over = None;
        match (target, &mut self.new_stage) {
            (Target::Stage(at), _) => {
                let fields = self.fields();
                let change = fields.and_then(|fields| changes::add_arm(&fields, at, arm));
                if let Some(change) = change {
                    self.change(change, window, cx);
                }
            }
            (Target::NewStage, Some(stage)) => {
                stage.arm = Some(arm.to_string());
                self.add_the_stage(window, cx);
            }
            (Target::NewStage, None) => self.start_a_stage(Some(arm.to_string()), window, cx),
        }
        cx.notify();
    }

    pub(super) fn set_the_loops_model(
        &mut self,
        model: Option<ModelSetting>,
        cx: &mut Context<LoopCanvas>,
    ) {
        let change = LoopChange::Model { model };
        self.in_the_window(cx, |canvas, window, cx| canvas.change(change, window, cx));
    }

    pub(super) fn set_the_stages_model(
        &mut self,
        model: Option<ModelSetting>,
        cx: &mut Context<LoopCanvas>,
    ) {
        let (Some(fields), Some(Picked::Entry { at })) = (self.fields(), &self.picked) else {
            return;
        };
        if let Some(change) = changes::in_stage(&fields, *at, |stage| stage.model = model) {
            self.in_the_window(cx, |canvas, window, cx| canvas.change(change, window, cx));
        }
    }

    pub(super) fn in_the_window(
        &self,
        cx: &mut Context<LoopCanvas>,
        act: impl FnOnce(&mut LoopCanvas, &mut Window, &mut Context<LoopCanvas>) + 'static,
    ) {
        let (canvas, window) = (cx.entity(), self.window);
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| {
                    canvas.update(cx, |canvas, cx| act(canvas, window, cx));
                })
                .ok();
        });
    }
}
