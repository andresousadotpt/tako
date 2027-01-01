use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::task::{
    LoopRun, LoopRunState, LoopStopped, Plan, RunStageArm, RunStageArmState, SentBack, StakesWentUp,
};
use tako_terminal::visible;

use super::words::what_you_wrote;
use super::{LoopRunCard, look};
use crate::arm_chip::{chip, context_of, dot};
use crate::labels;
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::parts::error_line::{ask_button, error_box};
use crate::parts::notice::{Notice, notice, notice_with_a_field};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::session_view::Target;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

fn stakes_went_up(why: &StakesWentUp, cx: &App) -> AnyElement {
    let shown = Notice {
        dot: cx.palette().soon,
        title: labels::task::HIGH_STAKES_NOW.into(),
        lines: vec![labels::task::why_the_stakes_went_up(why).into()],
    };
    div()
        .debug_selector(|| "stakes-went-up".to_string())
        .child(notice(shown, Vec::new(), cx))
        .into_any_element()
}

struct Ask {
    title: String,
    lines: Vec<String>,
    button: &'static str,
}

impl LoopRunCard {
    pub(super) fn below_the_strip(
        &self,
        run: &LoopRun,
        plan: Option<&Plan>,
        window: &Window,
        cx: &Context<LoopRunCard>,
    ) -> Vec<AnyElement> {
        let mut below = match &run.state {
            LoopRunState::Running | LoopRunState::WaitsForYourPart | LoopRunState::Done => {
                self.who_works(run, plan, cx)
            }
            LoopRunState::WaitsForGo => Vec::new(),
            LoopRunState::WaitsForYou { text, .. } => {
                let gate = Ask {
                    title: labels::loop_run::YOUR_TURN.to_string(),
                    lines: text.iter().map(|text| visible(text)).collect(),
                    button: labels::loop_run::CONTINUE,
                };
                vec![self.ask(gate, self.field_of_the_gate(window, cx), cx)]
            }
            LoopRunState::Stopped { why } => self.stopped(run, plan, why, cx),
        };
        let went_up = plan.and_then(|plan| plan.stakes_went_up.as_ref());
        let went_up = went_up.filter(|_| run.state != LoopRunState::Done);
        below.extend(went_up.map(|why| stakes_went_up(why, cx)));
        below.extend(what_you_wrote(run, cx));
        below.extend(self.error.clone().map(|error| {
            div()
                .debug_selector(|| "loop-error".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().error))
                .child(error)
                .into_any_element()
        }));
        below
    }

    fn who_works(
        &self,
        run: &LoopRun,
        plan: Option<&Plan>,
        cx: &Context<LoopRunCard>,
    ) -> Vec<AnyElement> {
        if let Some(back) = &run.sent_back {
            return vec![why_it_went_back(back, cx)];
        }
        let arms = look::arms_to_show(run);
        if arms.is_empty() {
            return Vec::new();
        }
        let palette = cx.palette();
        let chips = arms.into_iter().map(|arm| self.arm(arm, plan, cx));
        let row = div()
            .debug_selector(|| "loop-arms-now".to_string())
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px(px(10.))
            .py(px(7.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .children(chips)
            .into_any_element();
        let counts = (run.state == LoopRunState::Done)
            .then(|| note(labels::loop_run::COUNTS_AS_YES.into(), cx));
        std::iter::once(row).chain(counts).collect()
    }

    fn arm(
        &self,
        arm: &RunStageArm,
        plan: Option<&Plan>,
        cx: &Context<LoopRunCard>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let id = format!("loop-arm-{}", arm.arm);
        let selector = id.clone();
        let is_picked = self.is_picked(&arm.arm, cx);
        let role = if is_picked {
            TextRole::Button
        } else {
            TextRole::Detail
        };
        let gave_no_result = arm.state == RunStageArmState::GaveNoResult;
        let (note, color) = if gave_no_result {
            let note = labels::loop_run::NO_RESULT.to_string();
            (Some(note), palette.soon)
        } else {
            let plan = plan.filter(|_| !self.is_hidden(&arm.arm, cx));
            (labels::loop_run::step_of(arm, plan), palette.muted)
        };
        let dot_color = match arm.state {
            RunStageArmState::Working => palette.tako_blue,
            RunStageArmState::Done | RunStageArmState::GaveNoResult => palette.success,
            RunStageArmState::SaidNo | RunStageArmState::Stopped => palette.soon,
            RunStageArmState::Failed => palette.error,
        };
        let picking = arm.arm.clone();
        chip(id, is_picked, cx)
            .button_named(visible(&arm.name))
            .aria_selected(is_picked)
            .debug_selector(move || selector)
            .on_click(cx.listener(move |card, _, _, cx| {
                let target = Target::Arm(picking.clone());
                card.view.update(cx, |view, cx| view.pick(target, cx)).ok();
            }))
            .child(dot(hsla(dot_color)))
            .child(
                div()
                    .text_role(role, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&arm.name)),
            )
            .children(badge_unless_scratch(&arm.repo.0, BadgeSize::Small, cx))
            .children(note.map(|note| div().text_color(hsla(color)).child(note)))
            .children(self.context_of(&arm.arm, cx))
    }

    fn is_hidden(&self, arm: &ArmId, cx: &App) -> bool {
        let view = self.view.upgrade();
        let live = view.as_ref().and_then(|view| view.read(cx).live(cx));
        let task = live.and_then(|live| live.info().task.as_ref());
        task.is_some_and(|task| task.hides(arm))
    }

    fn context_of(&self, arm: &ArmId, cx: &App) -> Option<impl IntoElement> {
        let view = self.view.upgrade()?;
        let info = view.read(cx).live(cx)?.arm_info(arm)?;
        context_of(info, cx)
    }

    fn is_picked(&self, arm: &ArmId, cx: &App) -> bool {
        let view = self.view.upgrade();
        view.is_some_and(|view| view.read(cx).target(cx) == Target::Arm(arm.clone()))
    }

    fn has_no_source(&self, cx: &Context<LoopRunCard>) -> AnyElement {
        let view = self.view.upgrade();
        let live = view.as_ref().and_then(|view| view.read(cx).live(cx));
        let task = live.and_then(|live| live.info().task.as_ref());
        let learning = task.and_then(|task| task.learning.as_ref());
        let topic = learning.map_or("", |learning| learning.topic.name.as_str());
        let shown = Notice {
            dot: cx.palette().soon,
            title: labels::loop_run::no_source_for(topic).into(),
            lines: vec![labels::loop_run::ONLY_WHAT_A_SOURCE_SHOWS.into()],
        };
        notice(shown, Vec::new(), cx).into_any_element()
    }

    fn stopped(
        &self,
        run: &LoopRun,
        plan: Option<&Plan>,
        why: &LoopStopped,
        cx: &Context<LoopRunCard>,
    ) -> Vec<AnyElement> {
        let ask = match why {
            LoopStopped::ArmFailed { name, error } => {
                return self.arm_failed(run, name, error.as_deref(), cx);
            }
            LoopStopped::NoSource => return vec![self.has_no_source(cx)],
            LoopStopped::ByYou { name } => Ask {
                title: labels::loop_run::you_stopped(name),
                lines: vec![labels::loop_run::WHAT_IT_CHANGED_STAYS.to_string()],
                button: labels::loop_run::GO_ON_WITHOUT_IT,
            },
            LoopStopped::SaidNoTooOften {
                name,
                times,
                why,
                back_to,
            } => {
                let tell = back_to.as_deref().map(labels::loop_run::go_on_or_tell);
                Ask {
                    title: labels::loop_run::said_no(name, *times),
                    lines: std::iter::once(visible(why)).chain(tell).collect(),
                    button: labels::loop_run::GO_ON,
                }
            }
            LoopStopped::TakodCrashed => {
                let arms = look::stage_now(run).map_or(&[][..], |stage| &stage.arms);
                let is_done = |arm: &&RunStageArm| arm.state == RunStageArmState::Done;
                let arm = arms.iter().find(|arm| !is_done(arm));
                Ask {
                    title: labels::loop_run::THE_LOOP_STOPPED.to_string(),
                    lines: vec![labels::loop_run::tako_stopped_during(arm, plan)],
                    button: labels::loop_run::GO_ON,
                }
            }
        };
        vec![self.ask(ask, None, cx)]
    }

    fn arm_failed(
        &self,
        run: &LoopRun,
        name: &str,
        error: Option<&str>,
        cx: &Context<LoopRunCard>,
    ) -> Vec<AnyElement> {
        let arms = look::stage_now(run).map_or(&[][..], |stage| &stage.arms);
        let arm = arms
            .iter()
            .find(|arm| arm.state == RunStageArmState::Failed)
            .map(|arm| arm.arm.clone());
        let failure = arm.as_ref().and_then(|arm| self.failure_of(arm, cx));
        let title = failure
            .map(|failure| failure.message.as_str())
            .or(error)
            .map_or_else(|| labels::loop_run::has_failed(name), visible);
        let output = failure.map(|failure| visible(failure.stderr.trim()));
        let text = div()
            .child(div().text_role(TextRole::Button, cx).child(title))
            .children(
                output
                    .filter(|output| !output.is_empty())
                    .map(|output| div().pt(px(3.)).line_clamp(3).child(output)),
            );
        let ask = arm.clone().filter(|_| failure.is_some());
        let buttons =
            std::iter::once(self.go_on_button(labels::START_AGAIN, ButtonKind::Secondary, cx))
                .chain(ask.map(|arm| self.ask_an_agent(arm, cx)))
                .collect();
        let ask_error = arm.and_then(|arm| {
            let view = self.view.upgrade()?;
            view.read(cx).ask_error_of(&arm).cloned()
        });
        let failed = div()
            .debug_selector(|| "loop-arm-failed".to_string())
            .child(error_box(text, buttons, cx))
            .into_any_element();
        let goes_on = note(labels::loop_run::goes_on_when_done(name).into(), cx);
        [
            Some(failed),
            ask_error.map(|error| note(error.into(), cx)),
            Some(goes_on),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn failure_of<'a>(&self, arm: &ArmId, cx: &'a App) -> Option<&'a ArmFailed> {
        let session = self.session.as_ref()?;
        let live = self.connection.read(cx).live_sessions().session(session)?;
        live.failure(arm)
    }

    fn ask_an_agent(&self, arm: ArmId, cx: &Context<LoopRunCard>) -> Stateful<Div> {
        let view = self.view.clone();
        let on_ask = Rc::new(move |_: &_, _: &mut _, cx: &mut App| {
            view.update(cx, |view, cx| view.ask_an_agent(&arm, cx)).ok();
        });
        ask_button("loop-ask-an-agent", on_ask, cx)
            .debug_selector(|| "loop-ask-an-agent".to_string())
    }

    fn ask(&self, ask: Ask, field: Option<AnyElement>, cx: &Context<LoopRunCard>) -> AnyElement {
        let shown = Notice {
            dot: cx.palette().soon,
            title: ask.title.into(),
            lines: ask.lines.into_iter().map(SharedString::from).collect(),
        };
        let go_on = self.go_on_button(ask.button, ButtonKind::Primary, cx);
        notice_with_a_field(shown, vec![go_on.into_any_element()], field, cx)
            .debug_selector(|| "loop-waits".to_string())
            .into_any_element()
    }

    fn go_on_button(
        &self,
        label: &'static str,
        kind: ButtonKind,
        cx: &Context<LoopRunCard>,
    ) -> Stateful<Div> {
        let kind = if self.is_going_on {
            ButtonKind::Disabled
        } else {
            kind
        };
        button("loop-go-on", label, kind, cx)
            .debug_selector(|| "loop-go-on".to_string())
            .on_click(cx.listener(|card, _, _, cx| card.go_on(cx)))
    }
}

fn note(text: SharedString, cx: &App) -> AnyElement {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
        .into_any_element()
}

fn why_it_went_back(back: &SentBack, cx: &App) -> AnyElement {
    let palette = cx.palette();
    div()
        .debug_selector(|| "sent-back".to_string())
        .flex()
        .items_start()
        .gap(px(7.))
        .px(px(14.))
        .py(px(14.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(visible(&back.name)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text_soft))
                .child(visible(&back.why)),
        )
        .into_any_element()
}
