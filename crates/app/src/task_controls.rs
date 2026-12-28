use std::rc::Rc;

use gpui::{App, Entity, SharedString};
use tako_protocol::task::{ArmOff, PlanArm, PlanChange};

use crate::pick_a_loop::LoopMenu;

pub type OnTurnArmOn = Rc<dyn Fn(&PlanArm, ArmOff, &mut App)>;
pub type OnChangePlan = Rc<dyn Fn(PlanChange, &mut App)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CantTurnOn {
    pub arm_file: String,
    pub text: SharedString,
}

#[derive(Clone, Default)]
pub struct TaskControls {
    pub loop_menu: Option<Entity<LoopMenu>>,
    pub change_plan: Option<OnChangePlan>,
    pub turn_arm_on: Option<OnTurnArmOn>,
    pub cant_turn_on: Option<Entity<Option<CantTurnOn>>>,
}
