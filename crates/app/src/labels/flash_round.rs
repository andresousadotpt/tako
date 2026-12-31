use crate::flash_round::at_work::AtWork;

pub const TITLE: &str = "Flash round";
pub const NOT_NOW: &str = "Not now";
pub const START: &str = "Start";
pub const ESC: &str = "Esc";
pub const STOP: &str = "Stop";
pub const CLOSE: &str = "Close";
pub const SKIP: &str = "Skip";
pub const NEXT: &str = "Next";
pub const THE_ARMS_ARE_DONE: &str = "The arms are done. This is the last one.";
pub const PICK_IT_AGAIN: &str = "Pick it again to try once more.";
pub const RIGHT_THEN_NEXT: &str = "Right. Next";

pub fn offer(items: usize, at_work: AtWork) -> String {
    let items = match items {
        1 => "1 quick item".to_string(),
        many => format!("{many} quick items"),
    };
    let while_who_works = match at_work {
        AtWork::Arms(1) => "1 arm works".to_string(),
        AtWork::Arms(many) => format!("{many} arms work"),
        AtWork::BetweenStages => "the arms work".to_string(),
    };
    format!("{items} while {while_who_works}")
}

pub fn place(place: usize, total: usize) -> String {
    format!("{place} of {total}")
}

pub fn cant_save(why: &str) -> String {
    format!("tako can't save your answer: {why}")
}

pub fn wrong_then_next(right_answer: &str) -> String {
    format!("Wrong. The right answer is {right_answer}. {NEXT}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offer_says_how_many_items_and_arms() {
        let three = offer(3, AtWork::Arms(3));
        assert_eq!(three, "3 quick items while 3 arms work");
        assert_eq!(offer(1, AtWork::Arms(1)), "1 quick item while 1 arm works");
        let between = offer(2, AtWork::BetweenStages);
        assert_eq!(between, "2 quick items while the arms work");
    }
}
