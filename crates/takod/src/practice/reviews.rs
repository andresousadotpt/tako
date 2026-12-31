use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tako_protocol::storage::RepoId;

use super::shelf::PRACTICE;
use crate::json_lines::{self, Stamp};
use crate::trust::record::{create_folder, repo_folder};

pub const REVIEWS_FILE: &str = "reviews.jsonl";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    pub at: Timestamp,
    pub item: String,
    pub rating: Rating,
    pub seconds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arms_worked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_in: Option<AskedIn>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskedIn {
    FlashRound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    Again,
    Hard,
    Good,
    Easy,
}

#[derive(Debug, Default)]
pub struct ReviewLog {
    path: PathBuf,
    by_item: BTreeMap<String, Vec<Review>>,
    read_at: Option<Stamp>,
}

impl ReviewLog {
    pub fn of(home: &Path, repo: Option<&RepoId>) -> ReviewLog {
        let folder = match repo {
            Some(repo) => repo_folder(home, repo),
            None => home.join(PRACTICE),
        };
        ReviewLog::read(folder.join(REVIEWS_FILE))
    }

    fn read(path: PathBuf) -> ReviewLog {
        let read_at = json_lines::stamp_of(&path);
        let reviews = match json_lines::read_after::<Review>(&path, 0) {
            Ok(added) => added.lines,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "can't read your reviews");
                Vec::new()
            }
        };
        let mut log = ReviewLog {
            path,
            read_at,
            ..ReviewLog::default()
        };
        reviews.into_iter().for_each(|review| log.add(review));
        for own in log.by_item.values_mut() {
            own.sort_by_key(|review| review.at);
        }
        log
    }

    pub fn read_again(&mut self) {
        if json_lines::stamp_of(&self.path) != self.read_at {
            *self = ReviewLog::read(std::mem::take(&mut self.path));
        }
    }

    pub fn append(&mut self, review: Review) -> io::Result<()> {
        self.read_again();
        self.path.parent().map(create_folder).transpose()?;
        json_lines::append(&self.path, &review)?;
        self.read_at = json_lines::stamp_of(&self.path);
        self.add(review);
        Ok(())
    }

    fn add(&mut self, review: Review) {
        let own = self.by_item.entry(review.item.clone()).or_default();
        own.push(review);
    }

    pub fn since(&self, item: &str, made: Timestamp) -> &[Review] {
        let own = self.by_item.get(item).map_or(&[][..], Vec::as_slice);
        let first = own.partition_point(|review| review.at < made);
        &own[first..]
    }

    pub fn all(&self) -> impl Iterator<Item = &Review> {
        self.by_item.values().flatten()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn review(day: &str, rating: Rating) -> Review {
        Review {
            at: at(&format!("{day}T10:00:00Z")),
            item: "why-a-key".to_string(),
            rating,
            seconds: 12,
            arms_worked: Some(true),
            asked_in: Some(AskedIn::FlashRound),
        }
    }

    #[test]
    fn a_review_is_one_line_and_stays_after_a_restart() {
        let home = tempfile::tempdir().unwrap();
        let repo = RepoId("github.com/acme/api".to_string());
        let mut log = ReviewLog::of(home.path(), Some(&repo));
        log.append(review("2026-12-28", Rating::Good)).unwrap();
        let path = home.path().join("repos/github.com/acme/api/reviews.jsonl");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\"at\":\"2026-12-28T10:00:00Z\",\"item\":\"why-a-key\",\"rating\":\"good\",\"seconds\":12,\"arms_worked\":true,\"asked_in\":\"flash_round\"}\n"
        );
        fs::write(&path, "broken\n").unwrap();
        log.append(review("2026-12-30", Rating::Again)).unwrap();
        let again = ReviewLog::of(home.path(), Some(&repo));
        assert_eq!(again.all().count(), 1);
        assert_eq!(log.all().count(), 1);
    }

    #[test]
    fn a_review_of_an_older_item_with_the_same_name_doesnt_count() {
        let home = tempfile::tempdir().unwrap();
        let mut log = ReviewLog::of(home.path(), None);
        log.append(review("2026-12-01", Rating::Good)).unwrap();
        log.append(review("2026-12-28", Rating::Good)).unwrap();
        let made = at("2026-12-20T00:00:00Z");
        assert_eq!(log.since("why-a-key", made).len(), 1);
        assert_eq!(log.since("another", made).len(), 0);
    }
}
