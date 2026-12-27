use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Selectable;
use gpui_component::popover::Popover;
use tako_protocol::task::{Found, Plan, Stakes};

use crate::composer;
use crate::labels;
use crate::parts::button::text_button;
use crate::parts::dropdown::CHEVRON;
use crate::parts::raised::raised;
use crate::parts::repo_badge::name_of_repo;
use crate::pick_a_loop::{LoopMenu, MenuPlace, opens_the_menu};
use crate::task_controls::{OnPickStakes, TaskControls};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn render(plan: &Plan, controls: &TaskControls, cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "loop-line".to_string())
        .flex()
        .flex_col()
        .gap_2()
        .child(which_loop(plan, controls.loop_menu.as_ref(), cx))
        .child(what_tako_found(
            &plan.found,
            controls.pick_stakes.as_ref(),
            cx,
        ))
        .into_any_element()
}

fn which_loop(plan: &Plan, menu: Option<&Entity<LoopMenu>>, cx: &App) -> Div {
    let choice = &plan.loop_choice;
    let why = labels::task::why_this_loop(choice, &|repo| name_of_repo(repo, cx));
    name_and_why(&choice.runs, why, cx).children(menu.map(|menu| {
        let change = text_button(div().id("change-loop"), cx)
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

fn what_tako_found(found: &Found, pick_stakes: Option<&OnPickStakes>, cx: &App) -> Div {
    let palette = cx.palette();
    let has_menus = pick_stakes.is_some();
    let area = div()
        .flex()
        .gap_1p5()
        .child(
            div()
                .text_role(TextRole::MonoSmall, cx)
                .line_height(px(15.))
                .child(labels::task::area(found)),
        )
        .child(with_chevron(labels::task::how_known(found), has_menus));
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
        .child(chip(
            with_chevron(labels::task::intent(found), has_menus),
            cx,
        ))
        .child(chip(area, cx))
        .child(stakes(found.stakes, pick_stakes, cx))
}

fn chip(content: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(23.))
        .px_2()
        .rounded(px(6.))
        .bg(hsla(cx.palette().fill))
        .child(content)
}

fn with_chevron(text: &str, has_menu: bool) -> SharedString {
    if has_menu {
        format!("{text} {CHEVRON}").into()
    } else {
        text.to_string().into()
    }
}

fn stakes(picked: Stakes, pick: Option<&OnPickStakes>, cx: &App) -> AnyElement {
    let label = with_chevron(labels::task::stakes(picked), pick.is_some());
    let Some(pick) = pick.cloned() else {
        return chip(label, cx).into_any_element();
    };
    Popover::new("stakes-menu")
        .anchor(Anchor::TopLeft)
        .appearance(false)
        .trigger(StakesChip {
            label,
            is_open: false,
        })
        .content(move |_, _, cx| {
            raised(10., cx)
                .debug_selector(|| "stakes-menu".to_string())
                .occlude()
                .flex_col()
                .p_1()
                .children([Stakes::Low, Stakes::High].map(|stakes| {
                    let pick = Rc::clone(&pick);
                    stakes_row(stakes, stakes == picked, cx)
                        .on_click(move |_, window, cx| pick(stakes, window, cx))
                }))
        })
        .into_any_element()
}

#[derive(IntoElement)]
struct StakesChip {
    label: SharedString,
    is_open: bool,
}

impl Selectable for StakesChip {
    fn selected(mut self, selected: bool) -> Self {
        self.is_open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.is_open
    }
}

impl RenderOnce for StakesChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let chip = composer::chip("stakes", "stakes", cx).label(self.label);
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

fn stakes_row(stakes: Stakes, is_picked: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let title = labels::task::stakes(stakes);
    let (title, detail) = if is_picked {
        (format!("{title}  ✓"), palette.label)
    } else {
        (title.to_string(), palette.muted)
    };
    let row = div()
        .id(labels::task::stakes(stakes))
        .flex()
        .flex_col()
        .gap_0p5()
        .px(px(10.))
        .py_2()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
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
                .child(labels::task::what_stakes_mean(stakes)),
        );
    if is_picked { row.bg(hover) } else { row }
}
