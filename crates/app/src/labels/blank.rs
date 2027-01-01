use tako_protocol::blank::Blank;
use tako_terminal::visible;

use super::explain::ONE_GAP;
use crate::pull_requests::Offer;

pub const YOURS_TO_WRITE: &str = "Yours to write";
pub const WRITE_IT: &str = "Write it";
pub const HAND_IT_BACK: &str = "Hand it back";
pub const DONE: &str = "Done";
pub const YOUR_BLANK: &str = "Your blank";
pub const YOUR_BLANK_AND_NAMES: &str = "Your blank · ⌃Space shows names";
pub const IN_THE_SIDEBAR: &str = "1 part is yours to write";
pub const SEND_YOUR_ANSWER: &str = "send your answer";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhatWaits {
    ThePush(Offer),
    TheLoop,
    Nothing,
}

pub fn still_yours(waits: WhatWaits) -> String {
    let then = match waits {
        WhatWaits::ThePush(Offer::PushChanges) => ", then push the changes",
        WhatWaits::ThePush(Offer::OpenPrs | Offer::OpenMorePrs(_)) => ", then open the PR",
        WhatWaits::TheLoop => ", then the loop goes on",
        WhatWaits::Nothing => "",
    };
    format!("{IN_THE_SIDEBAR}. Write it or hand it back{then}.")
}

pub fn writes_it(blank: &Blank) -> String {
    let line = blank
        .only_line
        .map_or(String::new(), |line| format!("{} of ", line_number(line)));
    let (arm, function) = (visible(&blank.by.name), visible(blank.identifier()));
    format!("The {arm} writes {line}{function}().")
}

pub fn line_number(line: u32) -> String {
    format!("line {line}")
}

pub fn in_the_function(name: &str) -> String {
    format!("in {}", visible(name))
}

pub fn almost(gap: &str) -> String {
    format!("{ONE_GAP} {gap}")
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_blank;

    use super::*;

    #[test]
    fn the_line_says_what_waits_for_your_part() {
        for (waits, then) in [
            (WhatWaits::ThePush(Offer::OpenPrs), ", then open the PR."),
            (
                WhatWaits::ThePush(Offer::PushChanges),
                ", then push the changes.",
            ),
            (WhatWaits::TheLoop, ", then the loop goes on."),
            (WhatWaits::Nothing, "."),
        ] {
            let line = format!("1 part is yours to write. Write it or hand it back{then}");
            assert_eq!(still_yours(waits), line);
        }
    }

    #[test]
    fn the_arm_writes_what_you_hand_back() {
        let whole = sample_blank();
        assert_eq!(writes_it(&whole), "The Writer writes giveUp().");
        let line = Blank {
            only_line: Some(48),
            ..whole
        };
        assert_eq!(writes_it(&line), "The Writer writes line 48 of giveUp().");
    }
}
