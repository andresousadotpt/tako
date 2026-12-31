use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tako_protocol::learner::{BlackBox, HowSkipped, LearnerDebtResult, Question, SkippedLearning};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerRow {
    BlackBox(BlackBox),
    Skipped(Skips),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skips {
    pub question: Question,
    pub repo: Option<RepoId>,
    oldest: SkippedLearning,
    newer: Vec<SkippedLearning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToClear {
    pub repo: RepoId,
    pub path: String,
    pub session: Option<SessionId>,
    pub skip: Option<String>,
}

impl ToClear {
    pub fn of_a_skip(skip: &SkippedLearning) -> Option<ToClear> {
        Some(ToClear {
            repo: skip.repo.clone()?,
            path: skip.files.first()?.clone(),
            session: skip.session.clone(),
            skip: Some(skip.debt.clone()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownRow {
    pub row: LedgerRow,
    pub is_cleared: bool,
}

impl Skips {
    fn of(skip: SkippedLearning) -> Skips {
        Skips {
            question: skip.question,
            repo: skip.repo.clone(),
            oldest: skip,
            newer: Vec::new(),
        }
    }

    fn has_the_same_question(&self, skip: &SkippedLearning) -> bool {
        self.question == skip.question && self.repo == skip.repo
    }

    pub fn count(&self) -> usize {
        1 + self.newer.len()
    }

    pub fn file(&self) -> Option<&str> {
        self.oldest.files.first().map(String::as_str)
    }

    pub fn how(&self) -> Option<HowSkipped> {
        let how = self.oldest.how;
        let is_the_same = self.newer.iter().all(|skip| skip.how == how);
        how.filter(|_| is_the_same)
    }
}

impl LedgerRow {
    fn is_about_the_same_as(&self, other: &LedgerRow) -> bool {
        match (self, other) {
            (LedgerRow::BlackBox(one), LedgerRow::BlackBox(other)) => {
                one.repo == other.repo && one.path == other.path
            }
            (LedgerRow::Skipped(one), LedgerRow::Skipped(other)) => {
                one.question == other.question && one.repo == other.repo
            }
            _ => false,
        }
    }

    pub fn repo(&self) -> Option<&RepoId> {
        match self {
            LedgerRow::BlackBox(black_box) => Some(&black_box.repo),
            LedgerRow::Skipped(skips) => skips.repo.as_ref(),
        }
    }

    pub fn items(&self) -> usize {
        match self {
            LedgerRow::BlackBox(_) => 1,
            LedgerRow::Skipped(skips) => skips.count(),
        }
    }

    pub fn to_clear(&self) -> Option<ToClear> {
        match self {
            LedgerRow::BlackBox(black_box) => Some(ToClear {
                repo: black_box.repo.clone(),
                path: black_box.path.clone(),
                session: black_box.session.clone(),
                skip: None,
            }),
            LedgerRow::Skipped(skips) => ToClear::of_a_skip(&skips.oldest),
        }
    }

    fn since(&self) -> Timestamp {
        let since = match self {
            LedgerRow::BlackBox(black_box) => &black_box.since,
            LedgerRow::Skipped(skips) => &skips.oldest.at,
        };
        since.parse().unwrap_or(Timestamp::MAX)
    }

    pub fn since_day(&self, zone: &TimeZone) -> Date {
        self.since().to_zoned_datetime(zone.clone()).date()
    }
}

pub fn rows_of(debt: &LearnerDebtResult) -> Vec<LedgerRow> {
    let mut skipped = debt.skipped.clone();
    skipped.sort_by(|one, other| one.at.cmp(&other.at));
    let mut groups: Vec<Skips> = Vec::new();
    for skip in skipped {
        match groups
            .iter_mut()
            .find(|group| group.has_the_same_question(&skip))
        {
            Some(group) => group.newer.push(skip),
            None => groups.push(Skips::of(skip)),
        }
    }
    let boxes = debt.black_boxes.iter().cloned().map(LedgerRow::BlackBox);
    let mut rows: Vec<LedgerRow> = boxes
        .chain(groups.into_iter().map(LedgerRow::Skipped))
        .collect();
    rows.sort_by_key(LedgerRow::since);
    rows
}

pub fn with_the_cleared(now: Vec<LedgerRow>, before: &[ShownRow]) -> Vec<ShownRow> {
    let is_gone = |shown: &&ShownRow| !now.iter().any(|row| row.is_about_the_same_as(&shown.row));
    let cleared = before.iter().filter(is_gone).map(|shown| ShownRow {
        row: shown.row.clone(),
        is_cleared: true,
    });
    let cleared: Vec<ShownRow> = cleared.collect();
    let still_open = now.into_iter().map(|row| ShownRow {
        row,
        is_cleared: false,
    });
    let mut shown: Vec<ShownRow> = still_open.chain(cleared).collect();
    shown.sort_by_key(|shown| shown.row.since());
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn black_box(path: &str, day: u8) -> BlackBox {
        BlackBox {
            repo: RepoId("github.com/acme/api".to_string()),
            path: path.to_string(),
            times: 3,
            since: format!("2026-12-{day:02}T10:00:00Z"),
            session: None,
            learning_off: false,
        }
    }

    fn skip(debt: &str, question: Question, day: u8, how: Option<HowSkipped>) -> SkippedLearning {
        SkippedLearning {
            debt: debt.to_string(),
            question,
            at: format!("2026-12-{day:02}T10:00:00Z"),
            repo: Some(RepoId("github.com/acme/web".to_string())),
            files: vec![format!("src/{debt}.ts")],
            concepts: Vec::new(),
            session: None,
            how,
        }
    }

    fn debt(black_boxes: Vec<BlackBox>, skipped: Vec<SkippedLearning>) -> LearnerDebtResult {
        LearnerDebtResult {
            black_boxes,
            skipped,
        }
    }

    fn file(row: &LedgerRow) -> &str {
        match row {
            LedgerRow::BlackBox(black_box) => &black_box.path,
            LedgerRow::Skipped(skips) => skips.file().unwrap(),
        }
    }

    fn files(rows: &[ShownRow]) -> Vec<(&str, bool)> {
        let shown = rows.iter();
        shown
            .map(|shown| (file(&shown.row), shown.is_cleared))
            .collect()
    }

    #[test]
    fn the_oldest_comes_first_and_the_same_question_shares_a_row() {
        let pressed = Some(HowSkipped::Skipped);
        let skipped = vec![
            skip("late", Question::ExplainBack, 20, pressed),
            skip("early", Question::ExplainBack, 9, pressed),
            skip("cache", Question::Guess, 12, None),
        ];
        let rows = rows_of(&debt(vec![black_box("merge.ts", 10)], skipped));
        let shown: Vec<_> = rows.iter().map(|row| (file(row), row.items())).collect();
        let expected = [("src/early.ts", 2), ("merge.ts", 1), ("src/cache.ts", 1)];
        assert_eq!(shown, expected);
        let to_clear = rows[0].to_clear().unwrap();
        assert_eq!(to_clear.skip.as_deref(), Some("early"));
    }

    #[test]
    fn how_you_skipped_shows_only_when_its_the_same_for_all() {
        let mixed = vec![
            skip("a", Question::Guess, 9, Some(HowSkipped::Skipped)),
            skip("b", Question::Guess, 10, Some(HowSkipped::Peeked)),
        ];
        let rows = rows_of(&debt(Vec::new(), mixed));
        let LedgerRow::Skipped(skips) = &rows[0] else {
            panic!("a row of skips");
        };
        assert_eq!((skips.count(), skips.how()), (2, None));
    }

    #[test]
    fn a_row_that_went_away_stays_as_cleared_in_its_place() {
        let first = rows_of(&debt(
            vec![black_box("merge.ts", 9), black_box("dns.ts", 12)],
            Vec::new(),
        ));
        let before = with_the_cleared(first, &[]);
        assert_eq!(files(&before), [("merge.ts", false), ("dns.ts", false)]);
        let now = rows_of(&debt(vec![black_box("dns.ts", 12)], Vec::new()));
        let after = with_the_cleared(now.clone(), &before);
        assert_eq!(files(&after), [("merge.ts", true), ("dns.ts", false)]);
        let later = with_the_cleared(now, &after);
        assert_eq!(files(&later), [("merge.ts", true), ("dns.ts", false)]);
    }

    #[test]
    fn a_skip_with_no_file_cant_be_opened() {
        let mut no_file = skip("a", Question::Guess, 9, None);
        no_file.files.clear();
        let rows = rows_of(&debt(Vec::new(), vec![no_file]));
        assert_eq!(rows[0].to_clear(), None);
    }
}
