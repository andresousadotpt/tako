pub mod cards;
pub mod clock;
mod due;
pub mod explain;
pub mod in_the_run;
pub mod pick;
mod pretest;
pub mod row;
pub mod step_card;
pub mod steps;
pub mod strip;
pub mod trace;
pub mod used;
pub mod versions;

use gpui::App;

pub struct PickAnother;

pub struct StartTheChange(pub String);

pub fn bind_keys(cx: &mut App) {
    pick::bind_keys(cx);
    pretest::bind_keys(cx);
    due::bind_keys(cx);
    trace::bind_keys(cx);
}
