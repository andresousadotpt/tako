use gpui::{Context, Window};
use tako_protocol::practice::SetAside;

use super::FlashRound;

impl FlashRound {
    pub fn do_in_a_preview(
        &mut self,
        step: &str,
        window: &mut Window,
        cx: &mut Context<FlashRound>,
    ) {
        match step.split_once(' ').unwrap_or((step, "")) {
            ("start", _) => self.starts(window, cx),
            ("pick", place) => self.pick(place.parse().expect("a place"), window, cx),
            ("flip", _) => self.flips_or_goes_on(window, cx),
            ("too-hard", _) => self.set_aside(SetAside::TooHard, cx),
            ("flag", _) => self.set_aside(SetAside::Flagged, cx),
            ("arms", _) => {
                self.round.as_mut().expect("a round").arms_are_done = true;
                cx.notify();
            }
            _ => panic!("a flash round can't do {step}"),
        }
    }
}
