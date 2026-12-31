use tako_protocol::practice::{PracticeReply, Recall, RightAnswer, Tried};

use super::body::Body;
use super::check::GAP;
use super::item::{Item, ItemState};
use super::reviews::Rating;

const NOT_ITS_ANSWER: &str = "This item takes another kind of answer.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Rated(Recall),
    Right,
    Close,
    Wrong,
    TryAgain,
    CompareItYourself,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    pub mark: Mark,
    pub right: Option<RightAnswer>,
}

impl Mark {
    pub fn rating(self) -> Option<Rating> {
        match self {
            Mark::Rated(Recall::Forgot) | Mark::Wrong => Some(Rating::Again),
            Mark::Rated(Recall::WithEffort) | Mark::Right => Some(Rating::Good),
            Mark::Close => Some(Rating::Hard),
            Mark::Rated(Recall::Easily) => Some(Rating::Easy),
            Mark::TryAgain | Mark::CompareItYourself => None,
        }
    }

    pub fn of_a_test(reply: &PracticeReply, tried: &Tried) -> Mark {
        match (reply, tried) {
            (PracticeReply::Drill { is_late, .. }, Tried::Passed { .. }) => {
                Mark::of_a_drill(*is_late)
            }
            (PracticeReply::Drill { .. }, Tried::Failed { .. }) => Mark::TryAgain,
            _ => Mark::of(matches!(tried, Tried::Passed { .. })),
        }
    }

    fn of_a_drill(is_late: bool) -> Mark {
        if is_late { Mark::Close } else { Mark::Right }
    }

    fn of(is_right: bool) -> Mark {
        if is_right { Mark::Right } else { Mark::Wrong }
    }
}

pub fn mark(item: &Item, reply: &PracticeReply, source: Option<&str>) -> Result<Marked, String> {
    let head = &item.head;
    let has_changed = head.state == Some(ItemState::Changed);
    let marked = |mark, right| Ok(Marked { mark, right });
    match reply {
        PracticeReply::Rated { recall } => marked(Mark::Rated(*recall), None),
        PracticeReply::Words { .. } => marked(Mark::CompareItYourself, None),
        _ if has_changed => Err(NOT_ITS_ANSWER.to_string()),
        PracticeReply::Choice { choice } => {
            let right = head.right.and_then(|right| right.checked_sub(1));
            let right = right.filter(|_| *choice < head.choices.len());
            let right = right.ok_or(NOT_ITS_ANSWER)?;
            let shown = RightAnswer::Choice { choice: right };
            marked(Mark::of(*choice == right), Some(shown))
        }
        PracticeReply::Order { lines } => {
            if head.in_order.is_empty() {
                return Err(NOT_ITS_ANSWER.to_string());
            }
            let right = RightAnswer::Order {
                lines: head.in_order.clone(),
            };
            marked(Mark::of(*lines == head.in_order), Some(right))
        }
        PracticeReply::Gap { text, .. } => {
            let code = head.code.as_deref().ok_or(NOT_ITS_ANSWER)?;
            let right = source.and_then(|source| line_with_the_gap(code, source));
            let written = gap_line(code).map(|line| line.replacen(GAP, text, 1));
            let is_the_same = match (&right, &written) {
                (Some(right), Some(written)) => without_spaces(right) == without_spaces(written),
                _ => false,
            };
            let mark = if is_the_same {
                Mark::Right
            } else {
                Mark::CompareItYourself
            };
            marked(mark, right.map(|text| RightAnswer::Gap { text }))
        }
        PracticeReply::Drill { text, is_late, .. } => {
            let body = body_of(head.code.as_deref(), source)?;
            let is_the_same = body.as_ref().is_some_and(|body| body.is_the_same_as(text));
            let mark = if is_the_same {
                Mark::of_a_drill(*is_late)
            } else {
                Mark::CompareItYourself
            };
            marked(mark, body.map(|body| RightAnswer::Body { text: body.says }))
        }
        PracticeReply::ShowCode => {
            let body = body_of(head.code.as_deref(), source)?;
            let right = body.map(|body| RightAnswer::Body { text: body.says });
            marked(Mark::Wrong, right)
        }
    }
}

fn body_of(code: Option<&str>, source: Option<&str>) -> Result<Option<Body>, String> {
    let code = code.ok_or(NOT_ITS_ANSWER)?;
    Ok(source.and_then(|source| Body::in_source(code, source)))
}

fn gap_line(code: &str) -> Option<&str> {
    code.lines().find(|line| line.contains(GAP))
}

fn line_with_the_gap(code: &str, source: &str) -> Option<String> {
    let (before, after) = gap_line(code)?.split_once(GAP)?;
    let (before, after) = (without_spaces(before), without_spaces(after));
    let fits = |line: &str| {
        let line = without_spaces(line);
        line.len() > before.len() + after.len()
            && line.starts_with(&before)
            && line.ends_with(&after)
    };
    let above = |lines: &[&str], at: usize| at.checked_sub(1).map(|at| without_spaces(lines[at]));
    let code = lines_with_text(code);
    let gap = code.iter().position(|line| line.contains(GAP))?;
    let source = lines_with_text(source);
    let fitting: Vec<usize> = (0..source.len()).filter(|at| fits(source[*at])).collect();
    let is_below_the_same = |at: &&usize| above(&source, **at) == above(&code, gap);
    let found = match fitting.as_slice() {
        [only] => Some(only),
        many => many.iter().find(is_below_the_same),
    };
    found.map(|at| source[*at].trim().to_string())
}

fn lines_with_text(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .collect()
}

fn without_spaces(text: &str) -> String {
    text.split_whitespace().collect()
}

#[cfg(test)]
mod tests {
    use super::super::item::{Source, samples::why_a_key};
    use super::super::source_lines::SourceLines;
    use super::*;
    use tako_protocol::practice::ShownGap;

    const BACKOFF: &str = "function backoff(i) {\n  return 200 * 2 ** i\n}";

    fn item() -> Item {
        let lines = SourceLines::new("net.ts", "1-3".parse().unwrap(), BACKOFF);
        why_a_key(Source::Code(lines))
    }

    fn mark_of(item: &Item, reply: PracticeReply) -> Mark {
        mark(item, &reply, Some(BACKOFF)).unwrap().mark
    }

    #[test]
    fn a_choice_is_right_or_wrong_and_shows_the_right_one() {
        let item = item();
        let right = item.head.right.unwrap() - 1;
        let marked = mark(&item, &PracticeReply::Choice { choice: right }, None).unwrap();
        assert_eq!(marked.mark, Mark::Right);
        assert_eq!(marked.right, Some(RightAnswer::Choice { choice: right }));
        assert_eq!(
            mark_of(&item, PracticeReply::Choice { choice: right + 1 }),
            Mark::Wrong
        );
        assert!(mark(&item, &PracticeReply::Choice { choice: 9 }, None).is_err());
    }

    #[test]
    fn two_equal_lines_can_swap_places() {
        let mut item = item();
        let lines = |lines: [&str; 4]| lines.map(str::to_string).to_vec();
        item.head.in_order = lines(["a", "}", "b", "}"]);
        for (order, right) in [
            (["a", "}", "b", "}"], Mark::Right),
            (["b", "}", "a", "}"], Mark::Wrong),
        ] {
            let order = lines(order);
            assert_eq!(mark_of(&item, PracticeReply::Order { lines: order }), right);
        }
    }

    #[test]
    fn a_gap_is_right_when_it_says_what_the_source_says() {
        let mut item = item();
        item.head.code = Some("function backoff(i) {\n  return 200 * ____\n}".to_string());
        let gap = |text: &str| PracticeReply::Gap {
            text: text.to_string(),
            shown: ShownGap {
                code: String::new(),
                command: None,
            },
        };
        assert_eq!(mark_of(&item, gap("2**i")), Mark::Right);
        let other = mark(&item, &gap("(1 << i)"), Some(BACKOFF)).unwrap();
        assert_eq!(other.mark, Mark::CompareItYourself);
        assert_eq!(
            other.right,
            Some(RightAnswer::Gap {
                text: "return 200 * 2 ** i".to_string()
            })
        );
        let gone = mark(&item, &gap("2**i"), None).unwrap();
        assert_eq!(gone.right, None);
    }

    fn drill(text: &str, is_late: bool) -> PracticeReply {
        PracticeReply::Drill {
            text: text.to_string(),
            is_late,
            shown: ShownGap {
                code: String::new(),
                command: None,
            },
        }
    }

    #[test]
    fn a_drill_is_right_when_it_says_what_the_source_says() {
        let mut item = item();
        assert!(mark(&item, &drill("return 200 * 2 ** i", false), Some(BACKOFF)).is_err());
        item.head.code = Some("function backoff(i) {\n  ____\n}".to_string());
        let same = "return 200 * 2 ** i\n";
        assert_eq!(mark_of(&item, drill(same, false)), Mark::Right);
        assert_eq!(mark_of(&item, drill(same, true)), Mark::Close);
        let other = mark_of(&item, drill("return 200 * (1 << i)", false));
        assert_eq!(other, Mark::CompareItYourself);
        let looked = mark(&item, &PracticeReply::ShowCode, Some(BACKOFF)).unwrap();
        assert_eq!(looked.mark, Mark::Wrong);
        let text = "  return 200 * 2 ** i".to_string();
        assert_eq!(looked.right, Some(RightAnswer::Body { text }));
    }

    #[test]
    fn a_drill_whose_test_fails_counts_for_nothing_yet() {
        let passed = Tried::Passed {
            says: String::new(),
        };
        let failed = Tried::Failed {
            says: None,
            output: String::new(),
        };
        let mark = |is_late, tried| Mark::of_a_test(&drill("", is_late), tried);
        assert_eq!(mark(false, &passed).rating(), Some(Rating::Good));
        assert_eq!(mark(true, &passed).rating(), Some(Rating::Hard));
        assert_eq!(mark(false, &failed).rating(), None);
    }

    #[test]
    fn an_item_whose_code_changed_takes_only_words() {
        let mut item = item();
        item.head.state = Some(ItemState::Changed);
        let words = PracticeReply::Words {
            text: "It stops".to_string(),
        };
        assert_eq!(mark_of(&item, words), Mark::CompareItYourself);
        assert!(mark(&item, &PracticeReply::Choice { choice: 0 }, None).is_err());
    }
}
