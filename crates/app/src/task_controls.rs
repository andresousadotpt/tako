use std::rc::Rc;

use gpui::{App, Entity, Window};
use tako_protocol::task::PlanChange;

use crate::pick_a_loop::LoopMenu;

pub type OnUndoArmOff = Rc<dyn Fn(&str, &mut Window, &mut App)>;
pub type OnChangePlan = Rc<dyn Fn(PlanChange, &mut App)>;

#[derive(Clone, Default)]
pub struct TaskControls {
    pub loop_menu: Option<Entity<LoopMenu>>,
    pub change_plan: Option<OnChangePlan>,
    pub undo_arm_off: Option<OnUndoArmOff>,
}
