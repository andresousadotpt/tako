use gpui::SharedString;
use gpui_component::diff::DiffLinePosition;
use tako_protocol::arm::ArmId;
use tako_protocol::task::{Compare, CompareOutcome, Pin, PinKind, Task};

use crate::story_files::{LineKind, PatchLine, patch_lines, view_side};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedPin {
    pub pin: Pin,
    pub arm: ArmId,
    pub mark: PinMark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PinMark {
    RightGuess,
    WrongGuess,
    Surprise,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinPlace {
    Line {
        line: DiffLinePosition,
        kind: LineKind,
    },
    Header,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedPin {
    pub wanted: WantedPin,
    pub file: SharedString,
    pub place: PinPlace,
}

pub fn pins_of(task: &Task) -> Vec<WantedPin> {
    let of_compare = |compare: &Compare| {
        let arm = compare.by.arm.clone();
        let outcome = compare.outcome();
        let wanted = move |pin: &Pin| WantedPin {
            pin: pin.clone(),
            arm: arm.clone(),
            mark: mark_of(pin.kind, outcome),
        };
        compare.pins.iter().map(wanted).collect::<Vec<_>>()
    };
    task.compares.iter().flat_map(of_compare).collect()
}

fn mark_of(kind: PinKind, outcome: CompareOutcome) -> PinMark {
    match (kind, outcome) {
        (PinKind::Surprise, _) => PinMark::Surprise,
        (PinKind::Guess, CompareOutcome::Right | CompareOutcome::Close) => PinMark::RightGuess,
        (PinKind::Guess, CompareOutcome::Surprise | CompareOutcome::Gap) => PinMark::WrongGuess,
    }
}

pub fn place(pin: &Pin, file: &SharedString, hunks: &str) -> PinPlace {
    let wanted = pin.line as usize;
    let same_text = |line: PatchLine| {
        let number = line.number_on(pin.side)?;
        (line.text == pin.text).then_some((number, line.kind))
    };
    let nearest = patch_lines(hunks)
        .filter_map(same_text)
        .min_by_key(|(number, _)| number.abs_diff(wanted));
    nearest.map_or(PinPlace::Header, |(number, kind)| PinPlace::Line {
        line: DiffLinePosition::new(file.clone(), view_side(pin.side), number),
        kind,
    })
}

#[cfg(test)]
mod tests {
    use tako_protocol::task::DiffSide;
    use tako_testkit::sample_task;

    use super::*;

    const FILE: &str = "/w/src/sync/client.ts";
    const HUNKS: &str =
        "@@ -40,4 +40,6 @@\n sync() {\n-  push(a)\n+  retry(a)\n+  done()\n }\n+  done()\n \n";

    fn pin(side: DiffSide, line: u32, text: &str) -> Pin {
        let mut pin = sample_task("compare-open").compares[0].pins[0].clone();
        pin.side = side;
        pin.line = line;
        pin.text = text.to_string();
        pin
    }

    fn placed(side: DiffSide, line: u32, text: &str) -> Option<(usize, LineKind)> {
        match place(&pin(side, line, text), &FILE.into(), HUNKS) {
            PinPlace::Line { line, kind } => {
                assert_eq!(line.side(), view_side(side));
                Some((line.line(), kind))
            }
            PinPlace::Header => None,
        }
    }

    #[test]
    fn a_pin_sits_on_its_line() {
        let added = Some((41, LineKind::Added));
        assert_eq!(placed(DiffSide::New, 41, "  retry(a)"), added);
        let removed = Some((41, LineKind::Removed));
        assert_eq!(placed(DiffSide::Old, 41, "  push(a)"), removed);
    }

    #[test]
    fn a_pin_can_sit_on_a_line_that_didnt_change() {
        let old = Some((42, LineKind::Unchanged));
        assert_eq!(placed(DiffSide::Old, 42, "}"), old);
        let new = Some((43, LineKind::Unchanged));
        assert_eq!(placed(DiffSide::New, 43, "}"), new);
    }

    #[test]
    fn a_pin_follows_its_line_to_the_nearest_same_text() {
        assert_eq!(
            placed(DiffSide::New, 70, "  retry(a)"),
            Some((41, LineKind::Added))
        );
        assert_eq!(
            placed(DiffSide::New, 45, "  done()"),
            Some((44, LineKind::Added))
        );
        assert_eq!(
            placed(DiffSide::New, 41, "  done()"),
            Some((42, LineKind::Added))
        );
    }

    #[test]
    fn a_pin_with_no_line_left_sits_on_the_header() {
        assert_eq!(placed(DiffSide::New, 41, "  push(a)"), None);
        assert_eq!(placed(DiffSide::Old, 41, "  retry(a)"), None);
    }

    #[test]
    fn a_guess_has_a_check_mark_only_when_a_part_was_right() {
        let marks = |task: &Task| {
            let pins = pins_of(task);
            pins.iter().map(|wanted| wanted.mark).collect::<Vec<_>>()
        };
        let mut task = sample_task("compare-open");
        assert_eq!(marks(&task), [PinMark::RightGuess, PinMark::Surprise]);
        task.compares[0].guess[0].right = false;
        assert_eq!(marks(&task), [PinMark::WrongGuess, PinMark::Surprise]);
    }
}
