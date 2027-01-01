use std::collections::BTreeMap;

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, IntoElement, KeyBinding, ParentElement,
    Render, Window, actions, div,
};
use gpui_component::input::Escape;
use tako_app::live_sessions::LiveSession;
use tako_protocol::CallError;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Plan, PlanChange, PlanState, Step, StepId, StepState, Task};
use tako_protocol::types::{Empty, SessionId};

use crate::connection::Connection;
use crate::labels;
use crate::learning_session::PickAnother;
use crate::parts::covered::covered_steps;
use crate::parts::line_under_a_card::line_under_a_card;
use crate::parts::repo_badge::name_of_repo;
use crate::plan_card::drag::Dragging;
use crate::plan_card::edit::{EditedStep, StepEdit};
use crate::plan_card::order::{Direction, Move};
use crate::plan_card::rows::no_steps;
use crate::plan_card::trouble::{Tried, Trouble};
use crate::task_controls::TaskControls;
use crate::theme::TakoTheme;

mod after_go;
mod drag;
mod edit;
pub mod foot;
mod frame;
mod order;
mod rows;
mod to_learn;
mod trouble;

const KEY_CONTEXT: &str = "PlanStep";

actions!(
    plan,
    [MoveStepUp, MoveStepDown, EditStep, SkipOrRestoreStep]
);

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("alt-up", MoveStepUp, context),
        KeyBinding::new("alt-down", MoveStepDown, context),
        KeyBinding::new("enter", EditStep, context),
        KeyBinding::new("backspace", SkipOrRestoreStep, context),
    ]);
}

struct Dropped {
    revision: u32,
    change: Move,
}

pub struct PlanCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    controls: TaskControls,
    dropped: Option<Dropped>,
    dragging: Option<Dragging>,
    edit: Option<StepEdit>,
    trouble: Option<Trouble>,
    hovered: Option<StepId>,
    focus: BTreeMap<StepId, FocusHandle>,
    is_starting: bool,
}

impl EventEmitter<PickAnother> for PlanCard {}

impl PlanCard {
    pub fn new(connection: Entity<Connection>) -> PlanCard {
        PlanCard {
            connection,
            session: None,
            controls: TaskControls::default(),
            dropped: None,
            dragging: None,
            edit: None,
            trouble: None,
            hovered: None,
            focus: BTreeMap::new(),
            is_starting: false,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<PlanCard>) {
        if self.session == session {
            return;
        }
        *self = PlanCard {
            session,
            controls: self.controls.clone(),
            ..PlanCard::new(self.connection.clone())
        };
        cx.notify();
    }

    pub fn connect(&mut self, controls: TaskControls, cx: &mut Context<PlanCard>) {
        self.controls = controls;
        cx.notify();
    }

    pub fn state(&self, cx: &App) -> Option<PlanState> {
        self.plan(cx).map(|plan| plan.state)
    }

    pub fn can_go(&self, cx: &App) -> bool {
        !self.is_starting && !self.waits_for_your_guess(cx) && self.has_something_to_run(cx)
    }

    pub fn has_something_to_run(&self, cx: &App) -> bool {
        self.plan(cx).is_some_and(order::can_go)
            && !self.task(cx).is_some_and(Task::has_every_arm_off)
    }

    pub fn go(&mut self, cx: &mut Context<PlanCard>) {
        if !self.can_go(cx) {
            return;
        }
        let (Some(task), Some(plan)) = (self.task(cx), self.plan(cx)) else {
            return;
        };
        let (session, id, revision) = (task.session.clone(), task.task.clone(), plan.revision);
        self.is_starting = true;
        self.trouble = None;
        let starting = self.connection.update(cx, |connection, cx| {
            connection.start_task(session, id, revision, cx)
        });
        cx.notify();
        cx.spawn(async move |card, cx| {
            let started = starting.await;
            card.update(cx, |card, cx| {
                card.is_starting = false;
                card.show_trouble(&Tried::Go, &started);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn live<'a>(&self, cx: &'a App) -> Option<&'a LiveSession> {
        let session = self.session.as_ref()?;
        self.connection.read(cx).live_sessions().session(session)
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a Task> {
        self.live(cx)?.info().task.as_ref()
    }

    fn plan<'a>(&self, cx: &'a App) -> Option<&'a Plan> {
        self.task(cx)?.plan.as_ref()
    }

    fn repos(&self, cx: &App) -> Vec<RepoId> {
        let Some(live) = self.live(cx) else {
            return Vec::new();
        };
        let mut repos: Vec<RepoId> = Vec::new();
        for repo in live.info().repos_now() {
            if !repos.contains(repo) {
                repos.push(repo.clone());
            }
        }
        repos
    }

    fn steps(&self, cx: &App) -> Vec<Step> {
        let Some(plan) = self.plan(cx) else {
            return Vec::new();
        };
        match &self.dropped {
            Some(dropped) if dropped.revision == plan.revision => {
                order::moved(&plan.steps, &dropped.change)
            }
            _ => plan.steps.clone(),
        }
    }

    fn show_trouble(&mut self, tried: &Tried, result: &Result<Empty, CallError>) {
        if let Err(error) = result {
            self.trouble = Some(Trouble::of(tried, error));
        }
    }

    fn change(&mut self, change: PlanChange, tried: Tried, cx: &mut Context<PlanCard>) {
        let Some(changing) = self.send(change, cx) else {
            return;
        };
        cx.spawn(async move |card, cx| {
            let changed = changing.await;
            card.update(cx, |card, cx| {
                if changed.is_err() {
                    card.dropped = None;
                }
                card.show_trouble(&tried, &changed);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn send(
        &mut self,
        change: PlanChange,
        cx: &mut Context<PlanCard>,
    ) -> Option<gpui::Task<Result<Empty, CallError>>> {
        let task = self.task(cx)?;
        let (session, id) = (task.session.clone(), task.task.clone());
        self.trouble = None;
        cx.notify();
        Some(self.connection.update(cx, |connection, cx| {
            connection.change_plan(session, id, change, cx)
        }))
    }

    fn number_of(&self, step: &StepId, cx: &App) -> usize {
        order::position_of(&self.steps(cx), step).map_or(0, |place| place + 1)
    }

    fn use_steps(&mut self, cx: &mut Context<PlanCard>) {
        self.change(PlanChange::UseSteps, Tried::UseSteps, cx);
    }

    fn try_again(&mut self, cx: &mut Context<PlanCard>) {
        self.change(PlanChange::TryAgain, Tried::TryAgain, cx);
    }

    fn move_step(&mut self, change: Option<Move>, cx: &mut Context<PlanCard>) {
        let (Some(change), Some(plan)) = (change, self.plan(cx)) else {
            return;
        };
        let revision = plan.revision;
        let tried = Tried::MoveStep(self.number_of(&change.step, cx));
        self.dropped = Some(Dropped {
            revision,
            change: change.clone(),
        });
        let Move { step, after } = change;
        self.change(PlanChange::Move { step, after }, tried, cx);
    }

    fn drop_step(&mut self, step: &StepId, target: &StepId, cx: &mut Context<PlanCard>) {
        self.move_step(order::dropped_on(&self.steps(cx), step, target), cx);
    }

    fn move_one_place(&mut self, step: &StepId, direction: Direction, cx: &mut Context<PlanCard>) {
        self.move_step(order::one_place(&self.steps(cx), step, direction), cx);
    }

    fn skip_or_restore(&mut self, step: &StepId, cx: &mut Context<PlanCard>) {
        let state = self
            .steps(cx)
            .iter()
            .find(|listed| listed.step == *step)
            .map(|listed| listed.state);
        let number = self.number_of(step, cx);
        let step = step.clone();
        match state {
            Some(StepState::Waiting) => {
                self.change(PlanChange::Skip { step }, Tried::SkipStep(number), cx)
            }
            Some(StepState::Skipped) => {
                self.change(PlanChange::Restore { step }, Tried::RestoreStep(number), cx)
            }
            _ => {}
        }
    }

    fn edit_step(&mut self, step: &Step, window: &mut Window, cx: &mut Context<PlanCard>) {
        let edited = EditedStep::InThePlan(step.step.clone());
        self.edit = Some(StepEdit::open(
            edited,
            &step.text,
            step.repo.clone(),
            window,
            cx,
        ));
        cx.notify();
    }

    fn add_step(&mut self, window: &mut Window, cx: &mut Context<PlanCard>) {
        let steps = self.steps(cx);
        let focused = self.focused_step(window);
        let after = order::place_for_a_new_step(&steps, focused.as_ref());
        let repo = after
            .as_ref()
            .and_then(|after| order::position_of(&steps, after))
            .map_or_else(
                || self.repos(cx).into_iter().next(),
                |place| steps[place].repo.clone(),
            );
        let edited = EditedStep::New { after };
        self.edit = Some(StepEdit::open(edited, "", repo, window, cx));
        cx.notify();
    }

    fn focused_step(&self, window: &Window) -> Option<StepId> {
        self.focus
            .iter()
            .find(|(_, focus)| focus.is_focused(window))
            .map(|(step, _)| step.clone())
    }

    fn cancel_edit(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<PlanCard>) {
        self.close_edit(window, cx);
    }

    fn close_edit(&mut self, window: &mut Window, cx: &mut Context<PlanCard>) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        let back_to = match &edit.edited {
            EditedStep::InThePlan(step) => Some(step),
            EditedStep::New { after } => after.as_ref(),
        };
        if let Some(focus) = back_to.and_then(|step| self.focus.get(step)) {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<PlanCard>) {
        let Some(edit) = self.edit.as_ref().filter(|edit| !edit.is_saving) else {
            return;
        };
        let change = edit.change(cx);
        let tried = match &edit.edited {
            EditedStep::InThePlan(step) => Tried::SaveStep {
                number: self.number_of(step, cx),
                repo: edit.repo_name(cx),
            },
            EditedStep::New { .. } => Tried::AddStep {
                repo: edit.repo_name(cx),
            },
        };
        self.set_saving(true);
        let Some(changing) = self.send(change, cx) else {
            return;
        };
        cx.spawn_in(window, async move |card, cx| {
            let changed = changing.await;
            card.update_in(cx, |card, window, cx| {
                card.set_saving(false);
                card.show_trouble(&tried, &changed);
                if changed.is_ok() {
                    card.close_edit(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_saving(&mut self, is_saving: bool) {
        if let Some(edit) = self.edit.as_mut() {
            edit.is_saving = is_saving;
        }
    }

    fn sync_focus(&mut self, steps: &[Step], cx: &mut Context<PlanCard>) {
        self.focus
            .retain(|step, _| order::position_of(steps, step).is_some());
        for step in steps {
            self.focus
                .entry(step.step.clone())
                .or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true));
        }
    }
}

impl PlanCard {
    pub fn waits_for_your_guess(&self, cx: &App) -> bool {
        let task = self.task(cx);
        task.is_some_and(|task| task.guess_to_wait_for().is_some())
    }

    fn covered(&self, steps: usize, cx: &App) -> Div {
        let head = frame::head(labels::guess::steps(steps), None, cx);
        let card = frame::card(cx).child(head).child(covered_steps(cx));
        div().child(card).child(line_under_a_card(
            labels::guess::STEPS_SHOW_LATER,
            cx.palette().muted,
            cx,
        ))
    }

    fn head(&self, plan: &Plan, is_empty: bool, cx: &App) -> Div {
        let (note, end) = match plan.state {
            PlanState::Writing => (
                labels::task::written_by(plan, false),
                labels::task::steps_so_far(plan).map(|text| frame::count(text, cx)),
            ),
            PlanState::Stopped => (
                labels::task::written_by(plan, is_empty),
                Some(frame::needs_you(labels::task::STOPPED, cx)),
            ),
            PlanState::Waiting => (
                labels::task::written_by(plan, is_empty),
                Some(frame::needs_you(labels::task::WAITING_FOR_YOU, cx)),
            ),
            PlanState::Approved => (
                labels::task::order_of_repos(plan, &|repo| name_of_repo(repo, cx)),
                Some(frame::count(labels::task::progress(plan), cx)),
            ),
        };
        frame::head(note, end, cx)
    }
}

impl Render for PlanCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<PlanCard>) -> impl IntoElement {
        let steps = self.steps(cx);
        self.sync_focus(&steps, cx);
        let Some(plan) = self.plan(cx).cloned() else {
            return div().into_any_element();
        };
        if let Some(own) = self.task(cx).and_then(|task| task.learning.as_ref()) {
            return self.to_learn(own, cx);
        }
        if self.waits_for_your_guess(cx) {
            return self.covered(steps.len(), cx).into_any_element();
        }
        let is_empty = steps.is_empty() && self.edit.is_none();
        let rows = self.rows(&plan, &steps, window, cx);
        let card = frame::card(cx).child(self.head(&plan, is_empty, cx));
        let card = match plan.state {
            PlanState::Approved => card.child(after_go::steps(rows)),
            _ => card
                .children(
                    (is_empty && runs_without_the_splitter(&plan)).then(|| no_steps(&plan, cx)),
                )
                .children(rows)
                .child(self.foot(&plan, cx)),
        };
        div()
            .child(card)
            .children(
                self.trouble
                    .as_ref()
                    .map(|trouble| frame::trouble_line(trouble, cx)),
            )
            .into_any_element()
    }
}

fn runs_without_the_splitter(plan: &Plan) -> bool {
    plan.state == PlanState::Waiting && plan.by.is_none()
}
