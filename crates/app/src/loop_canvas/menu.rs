use gpui::{AppContext, Context, Focusable, SharedString, Window};
use tako_protocol::loop_file::BackTo;

use super::{LoopCanvas, MenuOf, OpenMenu, Pick, Picked, changes, labels, panel};
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

impl LoopCanvas {
    pub(super) fn open_menu(
        &mut self,
        of: MenuOf,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let (Some(fields), Some(Picked::Entry { at })) = (self.fields(), &self.picked) else {
            return;
        };
        let Some(stage) = changes::stage_at(&fields, *at) else {
            return;
        };
        let choices: Vec<(String, Pick)> = match of {
            MenuOf::Runs => labels::RUNS_CHOICES
                .map(|runs| (labels::runs(runs).to_string(), Pick::Runs(runs)))
                .to_vec(),
            MenuOf::IfItFails => {
                let before = changes::stages_before(&fields, *at).into_iter();
                let back = before.map(|stage| {
                    (
                        labels::back_to(&stage.name),
                        Pick::BackTo(stage.name.clone()),
                    )
                });
                let go_on = (labels::GO_ON.to_string(), Pick::GoOn);
                std::iter::once(go_on).chain(back).collect()
            }
            MenuOf::AtMost => labels::MOST_TIMES
                .map(|times| (labels::times(times), Pick::AtMost(times)))
                .collect(),
        };
        let now = match of {
            MenuOf::Runs => Pick::Runs(stage.runs),
            MenuOf::IfItFails => stage
                .on_fail
                .as_ref()
                .map_or(Pick::GoOn, |back| Pick::BackTo(back.stage.clone())),
            MenuOf::AtMost => {
                Pick::AtMost(stage.on_fail.as_ref().map_or(1, |back| back.most_times))
            }
        };
        let picked = choices.iter().position(|(_, pick)| *pick == now);
        let (names, picks): (Vec<SharedString>, Vec<Pick>) = choices
            .into_iter()
            .map(|(name, pick)| (name.into(), pick))
            .unzip();
        let view = cx.new(|cx| {
            ChoiceMenu::new(names, picked, MenuKind::Plain, window, cx)
                .with_width(panel::FIELD_WIDTH)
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
        let (Some(pick), Some(fields), Some(Picked::Entry { at })) =
            (pick, self.fields(), &self.picked)
        else {
            return;
        };
        let change = changes::in_stage(&fields, *at, |stage| match pick {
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
}
