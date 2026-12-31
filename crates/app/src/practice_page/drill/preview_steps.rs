use std::time::Duration;

use gpui::{Context, Window};
use tako_protocol::practice::ItemRef;

use super::clock::Clock;
use crate::practice_page::PracticePage;

impl PracticePage {
    pub(in crate::practice_page) fn write_in_a_drill(
        &mut self,
        item: &ItemRef,
        seconds: u64,
        text: &str,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let text = text.replace("\\n", "\n");
        let drill = self.drill(item).expect("the drill is open");
        drill.clock = Clock::after(Duration::from_secs(seconds));
        let yours = drill.yours.clone();
        yours.update(cx, |yours, cx| yours.set_value(text, window, cx));
        cx.notify();
    }

    pub(in crate::practice_page) fn end_a_drill(
        &mut self,
        item: &ItemRef,
        does: &str,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        match does {
            "run" => self.run_the_test(item, window, cx),
            "look" => self.show_the_code(item, window, cx),
            "leave" => self.leave_the_editor(window, cx),
            _ => panic!("no step of a drill is named {does}"),
        }
    }
}
