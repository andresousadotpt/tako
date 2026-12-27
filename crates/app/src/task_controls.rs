use std::rc::Rc;

use gpui::{App, ClickEvent, Entity, Window};
use tako_protocol::task::Stakes;

use crate::pick_a_loop::LoopMenu;

pub type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type OnUndoArmOff = Rc<dyn Fn(&str, &mut Window, &mut App)>;
pub type OnPickStakes = Rc<dyn Fn(Stakes, &mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct TaskControls {
    pub loop_menu: Option<Entity<LoopMenu>>,
    pub pick_stakes: Option<OnPickStakes>,
    pub try_again: Option<OnClick>,
    pub undo_arm_off: Option<OnUndoArmOff>,
}
