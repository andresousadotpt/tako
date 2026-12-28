use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, IntoElement, Styled, Task, Window, px,
};

use tako_app::live_sessions::LiveSession;
use tako_protocol::CallError;
use tako_protocol::arm_file::{ArmOffPlace, ArmSetOffParams};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{ArmOff, PlanArm, PlanChange, PlanState};
use tako_protocol::types::{Empty, SessionId};

use super::SessionView;
use crate::labels;
use crate::pick_a_loop::cant_start::{CantStart, Tried, every_arm_is_off};
use crate::pick_a_loop::{LoopMenu, LoopMenuEvent, MenuPlace};
use crate::task_controls::{CantTurnOn, TaskControls};

pub struct NotStarted {
    text: String,
    cant_start: Option<CantStart>,
}

impl From<String> for NotStarted {
    fn from(text: String) -> NotStarted {
        NotStarted {
            text,
            cant_start: None,
        }
    }
}

impl From<CallError> for NotStarted {
    fn from(error: CallError) -> NotStarted {
        NotStarted {
            text: error.to_string(),
            cant_start: CantStart::of(Tried::StartAnArm, &error),
        }
    }
}

pub fn controls_of(menu: &Entity<LoopMenu>, cx: &mut Context<SessionView>) -> TaskControls {
    let view = cx.weak_entity();
    let changing = view.clone();
    TaskControls {
        loop_menu: Some(menu.clone()),
        turn_arm_on: Some(Rc::new(move |arm, off, cx| {
            view.update(cx, |view, cx| view.turn_on_again(arm, off, cx))
                .ok();
        })),
        cant_turn_on: Some(cx.new(|_| None)),
        change_plan: Some(Rc::new(move |change, cx| {
            changing
                .update(cx, |view, cx| view.change_the_plan(change, cx))
                .ok();
        })),
    }
}

async fn first_error(turning: Vec<Task<Result<Empty, CallError>>>) -> Option<CallError> {
    let mut first = None;
    for turned in turning {
        first = first.or(turned.await.err());
    }
    first
}

impl SessionView {
    pub(super) fn loop_menu_did(
        &mut self,
        _: &Entity<LoopMenu>,
        event: &LoopMenuEvent,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        match event {
            LoopMenuEvent::Failed(error) => self.show_error(error, cx),
            LoopMenuEvent::Picked { place, name } => {
                let blocked = self
                    .cant_start
                    .as_ref()
                    .filter(|blocked| blocked.tried == Tried::StartAnArm)
                    .filter(|_| *place == MenuPlace::CantStart);
                match blocked {
                    Some(blocked) => {
                        let typed = self.composer.read(cx).value().trim().to_string();
                        let prompt = blocked.with_another_loop(&typed, name);
                        self.start_with_another_loop(prompt, window, cx);
                    }
                    None => self.change_the_loop(name.clone(), cx),
                }
            }
        }
    }

    fn start_with_another_loop(
        &mut self,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if self.sending {
            return;
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value(prompt, window, cx));
        self.send(window, cx);
    }

    fn change_the_loop(&mut self, name: String, cx: &mut Context<SessionView>) {
        let Some(task) = self.task(cx) else {
            return;
        };
        let runs = task.plan.as_ref().map(|plan| &plan.loop_choice.runs);
        if runs == Some(&name) {
            return;
        }
        self.change_the_plan(PlanChange::Loop { name }, cx);
    }

    fn change_the_plan(&mut self, change: PlanChange, cx: &mut Context<SessionView>) {
        let Some(task) = self.task(cx) else {
            return;
        };
        let (session, id) = (task.session.clone(), task.task.clone());
        self.composer_error = None;
        self.cant_start = None;
        let changing = self.connection.update(cx, |connection, cx| {
            connection.change_plan(session.clone(), id, change, cx)
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let Err(error) = changing.await else {
                return;
            };
            view.update(cx, |view, cx| {
                if view.session.as_ref() != Some(&session) {
                    return;
                }
                view.show_not_started(NotStarted {
                    text: error.to_string(),
                    cant_start: CantStart::of(Tried::ChangeTheLoop, &error),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[cfg(test)]
    pub fn typed(&self, cx: &App) -> String {
        self.composer.read(cx).value().to_string()
    }

    #[cfg(test)]
    pub fn task_controls(&self) -> &TaskControls {
        &self.task_controls
    }

    fn turn_on_again(&mut self, arm: &PlanArm, off: ArmOff, cx: &mut Context<SessionView>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let turning: Vec<_> = self
            .places_of(off, &session, cx)
            .into_iter()
            .map(|place| ArmSetOffParams {
                name: arm.arm_file.clone(),
                is_off: false,
                place,
            })
            .map(|params| {
                self.connection
                    .update(cx, |connection, cx| connection.set_arm_off(params, cx))
            })
            .collect();
        self.show_cant_turn_on(None, cx);
        let (arm_file, name) = (arm.arm_file.clone(), arm.name.clone());
        cx.spawn(async move |view, cx| {
            let Some(error) = first_error(turning).await else {
                return;
            };
            let text = labels::task::cant_turn_on(&name, &error.to_string()).into();
            view.update(cx, |view, cx| {
                if view.session.as_ref() == Some(&session) {
                    view.show_cant_turn_on(Some(CantTurnOn { arm_file, text }), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn places_of(
        &self,
        off: ArmOff,
        session: &SessionId,
        cx: &Context<SessionView>,
    ) -> Vec<ArmOffPlace> {
        match off {
            ArmOff::Session => vec![ArmOffPlace::Session {
                session: session.clone(),
            }],
            ArmOff::You => vec![ArmOffPlace::You],
            ArmOff::NotNeeded => Vec::new(),
            ArmOff::Repos(repos) => {
                let info = self.live(cx).map(LiveSession::info);
                let folder_of = |repo: &RepoId| info?.folder_of(repo).map(Path::to_path_buf);
                let folders = repos.iter().filter_map(folder_of);
                folders.map(|folder| ArmOffPlace::Repo { folder }).collect()
            }
        }
    }

    pub(super) fn show_cant_turn_on(
        &self,
        failed: Option<CantTurnOn>,
        cx: &mut Context<SessionView>,
    ) {
        if let Some(shown) = &self.task_controls.cant_turn_on {
            shown.update(cx, |shown, cx| {
                *shown = failed;
                cx.notify();
            });
        }
    }

    pub(super) fn show_not_started(&mut self, not_started: NotStarted) {
        self.composer_error = not_started.cant_start.is_none().then_some(not_started.text);
        self.cant_start = not_started.cant_start;
    }

    pub(super) fn loop_cant_start(&self, cx: &App) -> Option<Div> {
        let cant_start = self.cant_start.as_ref()?;
        Some(cant_start.render(&self.loop_menu, cx).pb(px(8.)))
    }

    pub fn every_arm_is_off(&self, cx: &App) -> Option<AnyElement> {
        let task = self.task(cx)?;
        let plan = task
            .plan
            .as_ref()
            .filter(|plan| plan.state == PlanState::Waiting)?;
        let runs = &plan.loop_choice.runs;
        let shown = every_arm_is_off(&self.loop_menu, MenuPlace::EveryArmIsOff, runs, cx);
        Some(shown.into_any_element())
    }
}
