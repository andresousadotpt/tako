use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Selectable;
use gpui_component::popover::Popover;
use tako_protocol::task::{Found, FoundPart, Intent, Plan, PlanChange, PlanState, Stakes};

use crate::composer;
use crate::labels;
use crate::parts::button::text_button;
use crate::parts::dropdown::CHEVRON;
use crate::parts::raised::raised;
use crate::parts::repo_badge::name_of_repo;
use crate::pick_a_loop::{LoopMenu, MenuPlace, opens_the_menu};
use crate::task_controls::{OnChangePlan, TaskControls};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const INTENTS: [Intent; 7] = [
    Intent::Feature,
    Intent::Debug,
    Intent::Refactor,
    Intent::Research,
    Intent::Explore,
    Intent::Learning,
    Intent::Urgent,
];

pub fn render(plan: &Plan, controls: &TaskControls, cx: &App) -> AnyElement {
    let can_change = plan.state != PlanState::Approved;
    let change = controls.change_plan.as_ref().filter(|_| can_change);
    div()
        .debug_selector(|| "loop-line".to_string())
        .flex()
        .flex_col()
        .gap_2()
        .child(which_loop(plan, controls.loop_menu.as_ref(), cx))
        .child(what_tako_found(&plan.found, change, cx))
        .into_any_element()
}

fn which_loop(plan: &Plan, menu: Option<&Entity<LoopMenu>>, cx: &App) -> Div {
    let choice = &plan.loop_choice;
    let why = labels::task::why_this_loop(choice, &|repo| name_of_repo(repo, cx));
    name_and_why(&choice.runs, why, cx).children(menu.map(|menu| {
        let change = text_button(div().id("change-loop"), labels::task::CHANGE, cx)
            .debug_selector(|| "change-loop".to_string())
            .flex_none()
            .text_role(TextRole::Button, cx)
            .text_color(hsla(cx.palette().tako_blue_text))
            .child(labels::task::CHANGE);
        opens_the_menu(change, menu, MenuPlace::LoopLine, &choice.runs, cx)
    }))
}

pub fn name_and_why(runs: &str, why: String, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::task::loop_name(runs)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(why),
        )
}

fn what_tako_found(found: &Found, change: Option<&OnChangePlan>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.label))
        .child(
            div()
                .flex_none()
                .pr_0p5()
                .text_color(hsla(palette.muted))
                .child(labels::task::TAKO_FOUND),
        )
        .child(chip(FoundPart::Intent, found, change, cx))
        .child(chip(FoundPart::Area, found, change, cx))
        .child(chip(FoundPart::Stakes, found, change, cx))
}

fn chip(part: FoundPart, found: &Found, change: Option<&OnChangePlan>, cx: &App) -> AnyElement {
    let label = labels::task::found_part(part, found);
    let area = (part == FoundPart::Area).then(|| labels::task::area(found).into());
    let Some(change) = change.cloned() else {
        return plain_chip(area, label, cx).into_any_element();
    };
    let (chip_id, menu_id) = ids_of(part);
    let choices = Rc::new(choices_of(part, found));
    Popover::new(menu_id)
        .anchor(Anchor::TopLeft)
        .appearance(false)
        .trigger(MenuChip {
            id: chip_id,
            area,
            label: format!("{label} {CHEVRON}").into(),
            is_open: false,
        })
        .content(move |_, _, cx| {
            let popover = cx.entity();
            let rows = choices.iter().map(|choice| {
                let (change, popover) = (Rc::clone(&change), popover.clone());
                let picked = choice.change.clone();
                choice_row(part, choice, cx).on_click(move |_, window, cx| {
                    popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                    change(picked.clone(), cx);
                })
            });
            raised(10., cx)
                .debug_selector(move || menu_id.to_string())
                .occlude()
                .flex_col()
                .p_1()
                .children(rows)
        })
        .into_any_element()
}

fn ids_of(part: FoundPart) -> (&'static str, &'static str) {
    match part {
        FoundPart::Intent => ("intent", "intent-menu"),
        FoundPart::Area => ("area", "area-menu"),
        FoundPart::Stakes => ("stakes", "stakes-menu"),
    }
}

struct Choice {
    title: &'static str,
    detail: &'static str,
    is_picked: bool,
    change: PlanChange,
}

fn choices_of(part: FoundPart, found: &Found) -> Vec<Choice> {
    match part {
        FoundPart::Intent => INTENTS
            .into_iter()
            .map(|intent| Choice {
                title: labels::task::intent(intent),
                detail: labels::task::what_the_intent_is_for(intent),
                is_picked: found.intent == intent,
                change: PlanChange::Intent { intent },
            })
            .collect(),
        FoundPart::Area => [false, true]
            .into_iter()
            .map(|known| Choice {
                title: labels::task::do_you_know_it(known),
                detail: labels::task::what_knowing_it_changes(known),
                is_picked: found.known == known,
                change: PlanChange::Known { known },
            })
            .collect(),
        FoundPart::Stakes => [Stakes::Low, Stakes::High]
            .into_iter()
            .map(|stakes| Choice {
                title: labels::task::stakes(stakes),
                detail: labels::task::what_stakes_mean(stakes),
                is_picked: found.stakes == stakes,
                change: PlanChange::Stakes { stakes },
            })
            .collect(),
    }
}

fn plain_chip(area: Option<SharedString>, label: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(23.))
        .px_2()
        .rounded(px(6.))
        .bg(hsla(cx.palette().fill))
        .children(area.map(|area| name_of_the_area(area, cx)))
        .child(label)
}

fn name_of_the_area(area: SharedString, cx: &App) -> Div {
    div()
        .text_role(TextRole::MonoSmall, cx)
        .line_height(px(15.))
        .child(area)
}

#[derive(IntoElement)]
struct MenuChip {
    id: &'static str,
    area: Option<SharedString>,
    label: SharedString,
    is_open: bool,
}

impl Selectable for MenuChip {
    fn selected(mut self, selected: bool) -> Self {
        self.is_open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.is_open
    }
}

impl RenderOnce for MenuChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let chip = composer::chip(self.id, self.id, cx).accessibility_label(self.label.clone());
        let chip = match self.area {
            Some(area) => chip.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(name_of_the_area(area, cx))
                    .child(self.label),
            ),
            None => chip.label(self.label),
        };
        if self.is_open {
            let palette = cx.palette();
            chip.open(true)
                .bg(hsla(palette.background))
                .border_1()
                .border_color(hsla(palette.active))
        } else {
            chip
        }
    }
}

fn choice_row(part: FoundPart, choice: &Choice, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let ticks_its_name = part == FoundPart::Stakes;
    let detail = if choice.is_picked {
        palette.label
    } else {
        palette.muted
    };
    let title = if choice.is_picked && ticks_its_name {
        format!("{}  ✓", choice.title)
    } else {
        choice.title.to_string()
    };
    let words = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap_0p5()
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(detail))
                .child(choice.detail),
        );
    let selector = format!("pick-{}", choice.title.to_lowercase().replace(' ', "-"));
    let row = div()
        .id(choice.title)
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .px(px(10.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(words);
    let row = if ticks_its_name {
        row.py_2()
    } else {
        let tick = || {
            div()
                .flex_none()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(palette.tako_blue_text))
                .child("✓")
        };
        row.w(px(290.))
            .py(px(5.))
            .children(choice.is_picked.then(tick))
    };
    if choice.is_picked { row.bg(hover) } else { row }
}
