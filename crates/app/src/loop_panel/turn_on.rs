use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Selectable;
use gpui_component::popover::Popover;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{ArmOff, PlanArm};

use crate::labels;
use crate::parts::button::text_button;
use crate::parts::dropdown::CHEVRON;
use crate::parts::raised::raised;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::task_controls::OnTurnArmOn;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 250.;
const ROW_HEIGHT: f32 = 30.;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    repo: Option<RepoId>,
    label: String,
    place: ArmOff,
}

pub fn button(arm: &PlanArm, turn_on: &OnTurnArmOn, cx: &App) -> Option<AnyElement> {
    let off = arm.off.as_ref()?;
    match off {
        ArmOff::NotNeeded => None,
        ArmOff::Session => Some(undo(arm, turn_on, cx).into_any_element()),
        ArmOff::Repos(_) | ArmOff::You => {
            let choices = choices(off, &|repo| name_of_repo(repo, cx));
            Some(menu(arm, choices, turn_on))
        }
    }
}

fn undo(arm: &PlanArm, turn_on: &OnTurnArmOn, cx: &App) -> Stateful<Div> {
    let id = format!("undo-off-{}", arm.name);
    let (arm, turn_on) = (arm.clone(), Rc::clone(turn_on));
    link(id.into(), labels::task::UNDO.into(), cx)
        .on_click(move |_, _, cx| turn_on(&arm, ArmOff::Session, cx))
}

fn link(id: SharedString, label: SharedString, cx: &App) -> Stateful<Div> {
    let selector = id.to_string();
    text_button(div().id(id), label.clone(), cx)
        .debug_selector(move || selector)
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(label)
}

fn choices(off: &ArmOff, name_of: &dyn Fn(&RepoId) -> String) -> Vec<Choice> {
    let ArmOff::Repos(repos) = off else {
        return vec![Choice {
            repo: None,
            label: labels::EVERYWHERE.to_string(),
            place: off.clone(),
        }];
    };
    let in_all = (repos.len() > 1).then(|| Choice {
        repo: None,
        label: labels::task::in_all_repos(repos.len()),
        place: off.clone(),
    });
    let in_one = repos.iter().map(|repo| Choice {
        repo: Some(repo.clone()),
        label: labels::in_repo(&name_of(repo)),
        place: ArmOff::Repos(vec![repo.clone()]),
    });
    in_one.chain(in_all).collect()
}

fn menu(arm: &PlanArm, choices: Vec<Choice>, turn_on: &OnTurnArmOn) -> AnyElement {
    let id = format!("turn-on-{}", arm.arm_file);
    let (arm, turn_on) = (arm.clone(), Rc::clone(turn_on));
    Popover::new(SharedString::from(format!("{id}-menu")))
        .anchor(Anchor::TopRight)
        .appearance(false)
        .trigger(Trigger {
            id: id.into(),
            is_open: false,
        })
        .content(move |_, _, cx| {
            let popover = cx.entity();
            let rows = choices.iter().map(|choice| {
                let (arm, turn_on, popover) = (arm.clone(), Rc::clone(&turn_on), popover.clone());
                let place = choice.place.clone();
                row(choice, cx).on_click(move |_, window, cx| {
                    popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                    turn_on(&arm, place.clone(), cx);
                })
            });
            raised(10., cx)
                .debug_selector(|| "turn-on-menu".to_string())
                .occlude()
                .mt_1()
                .flex_col()
                .w(px(WIDTH))
                .p(px(6.))
                .child(heading(&arm, cx))
                .children(rows)
        })
        .into_any_element()
}

fn heading(arm: &PlanArm, cx: &App) -> Div {
    div()
        .px_2()
        .py(px(6.))
        .truncate()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::task::turn_on(&arm.name))
}

fn row(choice: &Choice, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let selector = format!("turn-on-{}", choice.label);
    let badge = choice.repo.as_ref();
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap_2()
        .h(px(ROW_HEIGHT))
        .px_2()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .children(badge.map(|repo| repo_badge(&repo.0, BadgeSize::Small, cx)))
        .child(div().min_w_0().truncate().child(choice.label.clone()))
}

#[derive(IntoElement)]
struct Trigger {
    id: SharedString,
    is_open: bool,
}

impl Selectable for Trigger {
    fn selected(mut self, selected: bool) -> Self {
        self.is_open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.is_open
    }
}

impl RenderOnce for Trigger {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let label = format!("{} {CHEVRON}", labels::task::TURN_ON);
        link(self.id, label.into(), cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels_of(off: &ArmOff) -> Vec<String> {
        let name_of = |repo: &RepoId| repo.0.clone();
        let choices = choices(off, &name_of).into_iter();
        choices.map(|choice| choice.label).collect()
    }

    fn repos(names: &[&str]) -> ArmOff {
        ArmOff::Repos(names.iter().map(|name| RepoId(name.to_string())).collect())
    }

    #[test]
    fn the_menu_has_each_place_where_the_arm_is_off() {
        assert_eq!(labels_of(&ArmOff::You), ["Everywhere"]);
        assert_eq!(labels_of(&repos(&["web"])), ["In web"]);
        assert_eq!(
            labels_of(&repos(&["web", "api"])),
            ["In web", "In api", "In both repos"]
        );
        assert_eq!(
            labels_of(&repos(&["web", "api", "sync"])).last().unwrap(),
            "In all 3 repos"
        );
    }
}
