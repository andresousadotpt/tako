use gpui::{
    App, Div, Entity, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::task::{LoopCantStartData, WhyNoLoop};
use tako_protocol::{CallError, code};
use tako_terminal::visible;

use super::{LoopMenu, MenuPlace, opens_the_menu};
use crate::labels;
use crate::loop_line;
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::error_box_with;
use crate::parts::notice::{Notice, notice};
use crate::parts::repo_badge::name_of_repo;
use crate::plan_card::foot::go_button;
use crate::theme::TakoTheme;
use crate::theme::type_scale::{TextRole, TextRoleExt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tried {
    StartAnArm,
    ChangeTheLoop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CantStart {
    pub tried: Tried,
    message: String,
    data: LoopCantStartData,
}

impl CantStart {
    pub fn of(tried: Tried, error: &CallError) -> Option<CantStart> {
        let CallError::Rpc(error) = error else {
            return None;
        };
        if error.code != code::LOOP_CANT_START {
            return None;
        }
        Some(CantStart {
            tried,
            message: error.message.clone(),
            data: error.data_as()?,
        })
    }

    pub fn with_another_loop(&self, prompt: &str, name: &str) -> String {
        let named = format!("/{}", self.data.loop_choice.runs);
        let task = prompt
            .strip_prefix(&named)
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            .unwrap_or(prompt)
            .trim_start();
        format!("/{name} {task}")
    }

    pub fn render(&self, menu: &Entity<LoopMenu>, cx: &App) -> Div {
        let choice = &self.data.loop_choice;
        let why = labels::task::where_the_loop_comes_from(choice, &|repo| name_of_repo(repo, cx));
        let below = match &self.data.why {
            WhyNoLoop::EveryArmIsOff => {
                every_arm_is_off(menu, MenuPlace::CantStart, &choice.runs, cx)
            }
            WhyNoLoop::BrokenFile { .. } | WhyNoLoop::Other => self.red_box(menu, cx),
        };
        div()
            .debug_selector(|| "loop-cant-start".to_string())
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(loop_line::name_and_why(&choice.runs, why, cx))
            .child(below)
    }

    fn red_box(&self, menu: &Entity<LoopMenu>, cx: &App) -> Div {
        let runs = &self.data.loop_choice.runs;
        let file = match &self.data.why {
            WhyNoLoop::BrokenFile { error } => Some(error),
            WhyNoLoop::EveryArmIsOff | WhyNoLoop::Other => None,
        };
        let why = file.map_or_else(
            || visible(&self.message),
            labels::task::why_the_file_is_broken,
        );
        let text = div()
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .child(labels::task::loop_cant_start(runs)),
            )
            .child(div().pt(px(3.)).child(why));
        let open = file.map(|error| {
            let path = error.path.clone();
            button("open-loop-file", labels::OPEN_FILE, ButtonKind::Primary, cx)
                .debug_selector(|| "open-loop-file".to_string())
                .on_click(move |_, _, cx| cx.open_with_system(&path))
                .into_any_element()
        });
        let pick = opens_the_menu(pick_button(cx), menu, MenuPlace::CantStart, runs, cx);
        let buttons = std::iter::once(pick.into_any_element()).chain(open);
        error_box_with(text, buttons.collect(), cx)
    }
}

pub fn every_arm_is_off(menu: &Entity<LoopMenu>, place: MenuPlace, runs: &str, cx: &App) -> Div {
    let pick = opens_the_menu(pick_button(cx), menu, place, runs, cx);
    notice(
        Notice {
            dot: cx.palette().faint,
            title: labels::task::EVERY_ARM_IS_OFF.into(),
            lines: vec![labels::task::TURN_ONE_ON.into()],
        },
        vec![
            pick.into_any_element(),
            go_button("go", false, cx).into_any_element(),
        ],
        cx,
    )
    .debug_selector(|| "every-arm-is-off".to_string())
}

fn pick_button(cx: &App) -> Stateful<Div> {
    button(
        "pick-another-loop-button",
        labels::task::PICK_ANOTHER_LOOP,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "pick-another-loop-button".to_string())
}

#[cfg(test)]
mod tests {
    use tako_protocol::RpcError;
    use tako_testkit::sample_task;

    use super::*;

    fn data(runs: &str) -> LoopCantStartData {
        let plan = sample_task("plan-waiting").plan.unwrap();
        let mut loop_choice = plan.loop_choice;
        loop_choice.runs = runs.to_string();
        LoopCantStartData {
            loop_choice,
            why: WhyNoLoop::Other,
        }
    }

    fn cant_start(runs: &str) -> CantStart {
        let error = RpcError::loop_cant_start("No loop is named x.", data(runs));
        CantStart::of(Tried::StartAnArm, &CallError::Rpc(error)).unwrap()
    }

    #[test]
    fn another_loop_takes_the_place_of_the_one_in_the_prompt() {
        let careful = cant_start("careful");
        for (prompt, sent) in [
            ("/careful Add retry", "/debug Add retry"),
            ("/careful\nAdd retry", "/debug Add retry"),
            ("Add retry", "/debug Add retry"),
            ("/carefully Add retry", "/debug /carefully Add retry"),
            ("/careful", "/debug "),
        ] {
            assert_eq!(careful.with_another_loop(prompt, "debug"), sent);
        }
    }

    #[test]
    fn another_error_isnt_about_a_loop() {
        let error = CallError::Rpc(RpcError::invalid_request("No"));
        assert_eq!(CantStart::of(Tried::StartAnArm, &error), None);
        assert_eq!(CantStart::of(Tried::StartAnArm, &CallError::Closed), None);
    }
}
