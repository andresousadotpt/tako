use gpui::{AppContext, Context, Focusable, SharedString, Window};
use tako_protocol::loop_file::{BackTo, LoopFields};
use tako_terminal::visible;

use super::moving::HeldArm;
use super::{LoopCanvas, MenuOf, OpenMenu, Pick, Picked, Target, changes, labels, panel};
use crate::labels::task::capitalized;
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

impl LoopCanvas {
    pub(super) fn open_menu(
        &mut self,
        of: MenuOf,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let Some((choices, now)) = self.choices(of) else {
            return;
        };
        let picked = choices.iter().position(|(_, pick)| *pick == now);
        let (names, picks): (Vec<SharedString>, Vec<Pick>) = choices
            .into_iter()
            .map(|(name, pick)| (name.into(), pick))
            .unzip();
        let kind = match of {
            MenuOf::StageOfTheArm => MenuKind::LastOneApart,
            MenuOf::Runs | MenuOf::IfItFails | MenuOf::AtMost => MenuKind::Plain,
        };
        let view = cx.new(|cx| {
            ChoiceMenu::new(names, picked, kind, window, cx).with_width(panel::FIELD_WIDTH)
        });
        let focus_before = window.focused(cx);
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |canvas, _, event, window, cx| match event {
            MenuEvent::Picked(choice) => canvas.picked_in_the_menu(*choice, window, cx),
            MenuEvent::Closed => canvas.close_the_menu(window, cx),
        });
        self.menu = Some(OpenMenu {
            of,
            picks,
            view,
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    fn choices(&self, of: MenuOf) -> Option<(Vec<(String, Pick)>, Pick)> {
        let fields = self.fields()?;
        match (of, self.picked.as_ref()?) {
            (MenuOf::StageOfTheArm, Picked::Arm { at, arm }) => {
                Some((stages_for(arm, *at, &fields), Pick::MoveTo(*at)))
            }
            (MenuOf::StageOfTheArm, Picked::Entry { .. }) => None,
            (of, picked) => choices_of_a_stage(of, picked.at(), &fields),
        }
    }

    pub(super) fn close_the_menu(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        if let Some(menu) = self.menu.take() {
            if let Some(before) = &menu.focus_before {
                before.focus(window, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn picked_in_the_menu(
        &mut self,
        choice: usize,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let menu = self.menu.as_ref();
        let pick = menu.and_then(|menu| menu.picks.get(choice).cloned());
        self.close_the_menu(window, cx);
        let (Some(pick), Some(fields), Some(picked)) = (pick, self.fields(), self.picked.clone())
        else {
            return;
        };
        let at = match picked {
            Picked::Arm { at, arm } => {
                let held = HeldArm {
                    name: arm,
                    from: Some(at),
                };
                self.move_from_the_menu(&held, &pick, window, cx);
                return;
            }
            Picked::Entry { at } => at,
        };
        let change = changes::in_stage(&fields, at, |stage| match pick {
            Pick::MoveTo(_) | Pick::MoveToANewStage => {}
            Pick::Runs(runs) => stage.runs = runs,
            Pick::GoOn => stage.on_fail = None,
            Pick::BackTo(to) => {
                let most_times = stage.on_fail.as_ref().map_or(2, |back| back.most_times);
                stage.on_fail = Some(BackTo {
                    stage: to,
                    most_times,
                });
            }
            Pick::AtMost(times) => {
                if let Some(back) = &mut stage.on_fail {
                    back.most_times = times;
                }
            }
        });
        if let Some(change) = change {
            self.change(change, window, cx);
        }
    }

    fn move_from_the_menu(
        &mut self,
        held: &HeldArm,
        pick: &Pick,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let target = match pick {
            Pick::MoveTo(at) => Target::Stage(*at),
            _ => Target::NewStage,
        };
        self.drop_an_arm(held, target, window, cx);
        if let Some(moved) = &self.moved {
            self.picked = Some(moved.part.clone());
            self.light_up(cx);
        }
    }
}

fn stages_for(arm: &str, at: usize, fields: &LoopFields) -> Vec<(String, Pick)> {
    let stages = changes::stages_it_can_be_in(fields, arm, at).into_iter();
    let stages = stages.map(|(at, stage)| (capitalized(&visible(&stage.name)), Pick::MoveTo(at)));
    let new_stage = (labels::NEW_STAGE_MENU.to_string(), Pick::MoveToANewStage);
    stages.chain([new_stage]).collect()
}

fn choices_of_a_stage(
    of: MenuOf,
    at: usize,
    fields: &LoopFields,
) -> Option<(Vec<(String, Pick)>, Pick)> {
    let stage = changes::stage_at(fields, at)?;
    let back = stage.on_fail.as_ref();
    match of {
        MenuOf::Runs => {
            let choices = labels::RUNS_CHOICES
                .map(|runs| (labels::runs(runs).to_string(), Pick::Runs(runs)))
                .to_vec();
            Some((choices, Pick::Runs(stage.runs)))
        }
        MenuOf::IfItFails => {
            let before = changes::stages_before(fields, at).into_iter();
            let before = before.map(|stage| {
                let name = labels::back_to(&stage.name);
                (name, Pick::BackTo(stage.name.clone()))
            });
            let go_on = (labels::GO_ON.to_string(), Pick::GoOn);
            let now = back.map_or(Pick::GoOn, |back| Pick::BackTo(back.stage.clone()));
            Some((std::iter::once(go_on).chain(before).collect(), now))
        }
        MenuOf::AtMost => {
            let choices =
                labels::MOST_TIMES.map(|times| (labels::times(times), Pick::AtMost(times)));
            let now = back.map_or(1, |back| back.most_times);
            Some((choices.collect(), Pick::AtMost(now)))
        }
        MenuOf::StageOfTheArm => None,
    }
}
