use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Div, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    px,
};
use gpui_base::ElementExt;
use tako_protocol::agent::Agent;
use tako_protocol::model::ModelSource;
use tako_protocol::task::{ArmOff, LoopChoice, LoopLevel, Plan, PlanArm, PlanChange};

use crate::labels;
use crate::model_picker::{Picker, choices, render_in_a_row};
use crate::parts::button::text_button;
use crate::parts::dropdown::CHEVRON;
use crate::parts::repo_badge::name_of_repo;
use crate::pick_a_loop::{LoopMenu, MenuPlace, opens_the_menu};
use crate::task_controls::{OnChangePlan, OnTurnArmOn, TaskControls};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

mod turn_on;

const TIGHT_UNDER: Pixels = px(460.);
const CORNERS: Pixels = px(10.);
const INNER_CORNERS: Pixels = px(9.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Room {
    Wide,
    Tight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    is_first: bool,
    is_last: bool,
}

impl Place {
    fn of(index: usize, count: usize) -> Place {
        Place {
            is_first: index == 0,
            is_last: index + 1 == count,
        }
    }

    fn round(self, row: Div) -> Div {
        let row = if self.is_first {
            row.rounded_t(INNER_CORNERS)
        } else {
            row
        };
        if self.is_last {
            row.rounded_b(INNER_CORNERS)
        } else {
            row
        }
    }
}

pub fn render(
    plan: &Plan,
    started: &[String],
    agents: &[Agent],
    controls: &TaskControls,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let measured = window.use_keyed_state("loop-panel-room", cx, |_, _| Room::Wide);
    let room = *measured.read(cx);
    let note = |text: &'static str| {
        div()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .debug_selector(move || text.to_string())
            .child(text)
    };
    div()
        .id("loop-panel")
        .debug_selector(|| "loop-panel".to_string())
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .p(px(28.))
                .child(title(plan, controls.loop_menu.as_ref(), cx))
                .child(which_loop(&plan.loop_choice, room, cx))
                .child(heading(labels::task::ARMS_THIS_LOOP_RUNS, cx))
                .child(arms(plan, started, agents, controls, room, cx))
                .children(cant_turn_on(plan, controls, cx))
                .children(what_a_change_does(plan).map(note))
                .child(note(labels::task::NO_ARM_LIMIT))
                .child(note(labels::task::FIRST_MODEL_THAT_IS_SET)),
        )
        .on_prepaint(move |bounds: Bounds<Pixels>, window, cx| {
            let fits = room_in(bounds.size.width);
            if fits != room {
                window.defer(cx, move |_, cx| {
                    measured.update(cx, |room, cx| {
                        *room = fits;
                        cx.notify();
                    });
                });
            }
        })
        .into_any_element()
}

fn cant_turn_on(plan: &Plan, controls: &TaskControls, cx: &App) -> Option<Div> {
    let failed = controls.cant_turn_on.as_ref()?.read(cx).as_ref()?;
    let is_still_off = |arm: &PlanArm| arm.arm_file == failed.arm_file && arm.off.is_some();
    plan.arms.iter().any(is_still_off).then(|| {
        div()
            .debug_selector(|| "cant-turn-on".to_string())
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().error))
            .child(failed.text.clone())
    })
}

fn what_a_change_does(plan: &Plan) -> impl Iterator<Item = &'static str> {
    let has = |is_so: fn(&PlanArm) -> bool| plan.arms.iter().any(is_so);
    let can_add = has(|arm| arm.off == Some(ArmOff::NotNeeded));
    let has_your_model = has(|arm| arm.model_from == Some(ModelSource::Task));
    [
        can_add.then_some(labels::task::ADD_IS_FOR_THIS_TASK),
        has_your_model.then_some(labels::task::HOLDS_FOR_THIS_TASK),
    ]
    .into_iter()
    .flatten()
}

fn room_in(width: Pixels) -> Room {
    if width < TIGHT_UNDER {
        Room::Tight
    } else {
        Room::Wide
    }
}

fn title(plan: &Plan, menu: Option<&Entity<LoopMenu>>, cx: &App) -> Div {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_h(px(25.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Heading, cx)
                .text_size(px(15.))
                .line_height(px(18.))
                .text_color(hsla(palette.text))
                .child(labels::task::loop_name(&plan.loop_choice.runs)),
        )
        .children(menu.map(|menu| {
            let pick = div()
                .id("pick-another-loop")
                .debug_selector(|| "pick-another-loop".to_string())
                .flex()
                .flex_none()
                .items_center()
                .h(px(25.))
                .px(px(10.))
                .rounded(px(6.))
                .border_1()
                .border_color(hsla(palette.border))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text))
                .child(format!("{} {CHEVRON}", labels::task::PICK_ANOTHER_LOOP));
            let runs = &plan.loop_choice.runs;
            opens_the_menu(pick, menu, MenuPlace::LoopPanel, runs, cx)
        }))
}

fn table(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .rounded(CORNERS)
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
}

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .text_role(TextRole::Section, cx)
        .font_weight(FontWeight::BOLD)
        .text_size(px(10.))
        .line_height(px(12.))
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn which_loop(choice: &LoopChoice, room: Room, cx: &App) -> Div {
    let used = labels::task::used_level(choice);
    let count = choice.levels.len();
    let rows = choice.levels.iter().enumerate().map(|(index, level)| {
        let is_used = used.is_some_and(|used| std::ptr::eq(used, level));
        let row = level_row(index + 1, level, choice, is_used, room, cx);
        if index + 1 == count {
            row.pb(px(10.)).rounded_b(INNER_CORNERS)
        } else {
            row
        }
    });
    table(cx)
        .debug_selector(|| "which-loop".to_string())
        .child(
            heading(labels::task::WHICH_LOOP_RUNS, cx)
                .px(px(14.))
                .pt(px(10.))
                .pb(px(6.)),
        )
        .children(rows)
}

fn level_row(
    number: usize,
    level: &LoopLevel,
    choice: &LoopChoice,
    is_used: bool,
    room: Room,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let label_width = match room {
        Room::Wide => px(110.),
        Room::Tight => px(70.),
    };
    let (role, color) = if is_used {
        (TextRole::Button, palette.tako_blue_text)
    } else {
        (TextRole::Detail, palette.muted)
    };
    let value = labels::task::level_value(level, choice, &|repo| name_of_repo(repo, cx));
    let row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .px(px(14.))
        .py(px(7.))
        .text_role(role, cx)
        .text_color(hsla(color))
        .child(
            div()
                .flex_none()
                .text_role(TextRole::MonoSmall, cx)
                .child(number.to_string()),
        )
        .child(
            div()
                .flex_none()
                .w(label_width)
                .whitespace_nowrap()
                .child(labels::task::level_name(level.from)),
        )
        .child(div().flex_1().min_w_0().truncate().child(value));
    if is_used {
        row.debug_selector(|| "used-level".to_string())
            .bg(hsla(palette.ice))
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Small, cx)
                    .child(labels::task::USED),
            )
    } else {
        row
    }
}

fn arms(
    plan: &Plan,
    started: &[String],
    agents: &[Agent],
    controls: &TaskControls,
    room: Room,
    cx: &App,
) -> Div {
    let count = plan.arms.len();
    let turn_on = controls.turn_arm_on.as_ref();
    let change = controls.change_plan.as_ref();
    let rows = plan.arms.iter().enumerate().map(|(index, arm)| {
        let row = Place::of(index, count).round({
            let change = change.filter(|_| !started.contains(&arm.stage));
            arm_row(arm, agents, turn_on, change, room, cx)
        });
        if index % 2 == 1 {
            row.bg(hsla(cx.palette().subtle))
        } else {
            row
        }
    });
    table(cx)
        .debug_selector(|| "loop-arms".to_string())
        .children(rows)
}

fn arm_row(
    arm: &PlanArm,
    agents: &[Agent],
    turn_on: Option<&OnTurnArmOn>,
    change: Option<&OnChangePlan>,
    room: Room,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let words = || {
        div()
            .min_w_0()
            .truncate()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(labels::task::arm_model(arm, agents, &|repo| {
                name_of_repo(repo, cx)
            }))
    };
    let picks = change.filter(|_| arm.off.is_none());
    let model = || match picks {
        Some(change) => model_menu(arm, agents, change, cx),
        None => words(),
    };
    let is_tight = room == Room::Tight;
    let names_several = matches!(&arm.off, Some(ArmOff::Repos(repos)) if repos.len() > 1);
    let goes_under_the_name = is_tight || names_several;
    let vertical = if is_tight { px(9.) } else { px(10.) };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .px(px(14.))
        .py(vertical)
        .child(
            div()
                .flex_none()
                .w(px(56.))
                .truncate()
                .text_role(TextRole::Section, cx)
                .text_color(hsla(palette.muted))
                .child(labels::task::stage(arm)),
        )
        .child(arm_name(arm, cx).children(goes_under_the_name.then(model)))
        .children((!goes_under_the_name).then(|| model().flex_none()))
        .children(turn_on.and_then(|turn_on| turn_on::button(arm, turn_on, cx)))
        .children(change.and_then(|change| change_button(arm, change, cx)))
}

fn model_menu(arm: &PlanArm, agents: &[Agent], change: &OnChangePlan, cx: &App) -> Div {
    let agent = arm.model.agent.as_deref().or_else(|| only_one(agents));
    let picker = Picker {
        choices: choices(Some(&arm.model), agent, agents, &[]),
        label: labels::task::arm_model(arm, agents, &|repo| name_of_repo(repo, cx)),
        can_clear: false,
        busy: false,
        is_off: false,
    };
    let (change, stage, arm_file) = (Rc::clone(change), arm.stage.clone(), arm.arm_file.clone());
    let pick = Rc::new(move |model, cx: &mut App| {
        let change_model = PlanChange::ArmModel {
            stage: stage.clone(),
            arm_file: arm_file.clone(),
            model,
        };
        change(change_model, cx);
    });
    let id = format!("arm-model-{}-{}", arm.stage, arm.arm_file);
    div().min_w_0().child(render_in_a_row(id, picker, pick))
}

fn only_one(agents: &[Agent]) -> Option<&str> {
    match agents {
        [only] => Some(only.name.as_str()),
        _ => None,
    }
}

fn change_button(arm: &PlanArm, change: &OnChangePlan, cx: &App) -> Option<Stateful<Div>> {
    let (stage, arm_file) = (arm.stage.clone(), arm.arm_file.clone());
    let (label, picked) = match (&arm.off, arm.model_from) {
        (Some(ArmOff::NotNeeded), _) => (
            labels::task::ADD_ARM,
            PlanChange::AddArm { stage, arm_file },
        ),
        (Some(_), _) => return None,
        (None, Some(ModelSource::Task)) => {
            let model = None;
            let undo = PlanChange::ArmModel {
                stage,
                arm_file,
                model,
            };
            (labels::task::UNDO, undo)
        }
        (None, _) if arm.stage == labels::task::WRITE_STAGE => return None,
        (None, _) => {
            let leave_out = PlanChange::LeaveOutArm { stage, arm_file };
            (labels::task::REMOVE_ARM, leave_out)
        }
    };
    let change = Rc::clone(change);
    let id = format!("change-arm-{}-{}", arm.stage, arm.arm_file);
    let selector = id.clone();
    let button = text_button(div().id(SharedString::from(id)), label, cx)
        .debug_selector(move || selector)
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(label)
        .on_click(move |_, _, cx| change(picked.clone(), cx));
    Some(button)
}

fn arm_name(arm: &PlanArm, cx: &App) -> Div {
    let palette = cx.palette();
    let name_of = |repo: &_| name_of_repo(repo, cx);
    let color = if arm.off.is_some() {
        palette.faint
    } else {
        palette.text
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(
            div()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(color))
                .child(labels::task::arm_in_the_loop(arm, &name_of)),
        )
        .children(labels::task::swapped_in(arm, &name_of).map(|note| {
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(note)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_under_460_px_is_tight() {
        assert_eq!(room_in(px(451.)), Room::Tight);
        assert_eq!(room_in(px(460.)), Room::Wide);
        assert_eq!(room_in(px(580.)), Room::Wide);
    }
}
