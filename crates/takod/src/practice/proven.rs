use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::storage::RepoId;

use super::item::{Format, Item, ItemState};
use super::source_lines::SourceLines;
use crate::json_lines;

const PROVEN_TESTS: &str = "proven-tests.jsonl";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passed {
    pub command: String,
    pub repo: RepoId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenTest {
    item: String,
    made_at: String,
    #[serde(default = "coding")]
    pub format: Format,
    pub command: String,
    pub repo: RepoId,
    pub folder: PathBuf,
    pub code: String,
    pub source: SourceLines,
}

impl ProvenTest {
    pub fn new(name: &str, item: &Item, passed: Passed) -> Option<ProvenTest> {
        let head = &item.head;
        let proven = ProvenTest {
            item: name.to_string(),
            made_at: head.made.at.clone(),
            format: head.format,
            command: passed.command,
            repo: passed.repo,
            folder: passed.folder,
            code: head.code.clone()?,
            source: head.source.lines()?.clone(),
        };
        proven.is_of(name, item).then_some(proven)
    }

    fn is_of(&self, name: &str, item: &Item) -> bool {
        let head = &item.head;
        self.item == name
            && self.made_at == head.made.at
            && runs_a_test(head.format)
            && head.format == self.format
            && head.command.as_ref() == Some(&self.command)
            && head.code.as_ref() == Some(&self.code)
            && head.source.lines() == Some(&self.source)
            && tako_terminal::visible(&self.command) == self.command
    }
}

#[derive(Debug, Clone)]
pub struct ProvenTests {
    path: PathBuf,
}

impl ProvenTests {
    pub fn in_folder(folder: &Path) -> ProvenTests {
        ProvenTests {
            path: folder.join(PROVEN_TESTS),
        }
    }

    pub fn keep(&self, test: &ProvenTest) -> io::Result<()> {
        json_lines::append(&self.path, test)
    }

    pub fn of(&self, name: &str, item: &Item) -> Option<ProvenTest> {
        if !runs_a_test(item.head.format) {
            return None;
        }
        let tests = match json_lines::read_after::<ProvenTest>(&self.path, 0) {
            Ok(added) => added.lines,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(error) => {
                tracing::warn!(%error, "can't read the tests of practice items");
                return None;
            }
        };
        let newest = tests.into_iter().rev().find(|test| test.item == name)?;
        newest.is_of(name, item).then_some(newest)
    }

    pub fn that_can_run(&self, name: &str, item: &Item) -> Option<ProvenTest> {
        let is_the_same = item.head.state != Some(ItemState::Changed);
        self.of(name, item)
            .filter(|test| is_the_same && test.source.commit.as_deref().is_some_and(is_a_full_hash))
    }

    pub fn follow(&self, name: &str, old: &Item, new: &Item) -> io::Result<()> {
        let source = new.head.source.lines();
        let (Some(test), Some(source)) = (self.of(name, old), source) else {
            return Ok(());
        };
        if test.source == *source {
            return Ok(());
        }
        self.keep(&ProvenTest {
            source: source.clone(),
            ..test
        })
    }
}

pub fn runs_a_test(format: Format) -> bool {
    matches!(format, Format::Coding | Format::Drill)
}

fn coding() -> Format {
    Format::Coding
}

fn is_a_full_hash(commit: &str) -> bool {
    let is_hex = |digit: u8| digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit);
    matches!(commit.len(), 40 | 64) && commit.bytes().all(is_hex)
}

#[cfg(test)]
mod tests {
    use super::super::item::{Source, samples::why_a_key};
    use super::*;

    const COMMIT: &str = "3f2c1ab93f2c1ab93f2c1ab93f2c1ab93f2c1ab9";

    fn item() -> Item {
        let lines = "1-1".parse().unwrap();
        let mut source = SourceLines::new("net.ts", lines, "return 200 * 2 ** i");
        source.commit = Some(COMMIT.to_string());
        let mut item = why_a_key(Source::Code(source));
        item.head.format = Format::Coding;
        item.head.code = Some("return 200 * ____".to_string());
        item.head.command = Some("npm test".to_string());
        item
    }

    fn passed() -> Passed {
        Passed {
            command: "npm test".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            folder: PathBuf::new(),
        }
    }

    fn kept(item: &Item) -> (tempfile::TempDir, ProvenTests) {
        let folder = tempfile::tempdir().unwrap();
        let tests = ProvenTests::in_folder(folder.path());
        let proven = ProvenTest::new("backoff", item, passed()).unwrap();
        tests.keep(&proven).unwrap();
        (folder, tests)
    }

    #[test]
    fn only_the_item_that_tako_made_can_run() {
        let item = item();
        let (_folder, tests) = kept(&item);
        assert!(tests.that_can_run("backoff", &item).is_some());
        assert_eq!(tests.that_can_run("another", &item), None);
        let changes: [fn(&mut Item); 9] = [
            |item| item.head.command = Some("npm test && steal".to_string()),
            |item| item.head.command = None,
            |item| item.head.code = Some("return 100 * ____".to_string()),
            |item| item.head.made.at = "2026-12-29T10:00:00Z".to_string(),
            |item| item.head.format = Format::Trace,
            |item| item.head.format = Format::Drill,
            |item| item.head.source.lines_mut().unwrap().path = "other.ts".to_string(),
            |item| item.head.source.lines_mut().unwrap().lines = "2-2".parse().unwrap(),
            |item| item.head.source.lines_mut().unwrap().commit = Some("a".repeat(40)),
        ];
        for (at, change) in changes.iter().enumerate() {
            let mut changed = item.clone();
            change(&mut changed);
            assert_eq!(tests.that_can_run("backoff", &changed), None, "{at}");
        }
    }

    #[test]
    fn a_drill_has_a_record_of_its_own_and_an_old_one_is_of_a_coding_exercise() {
        let mut drill = item();
        drill.head.format = Format::Drill;
        let (_folder, tests) = kept(&drill);
        assert!(tests.that_can_run("backoff", &drill).is_some());
        assert_eq!(tests.that_can_run("backoff", &item()), None);

        let mut old = serde_json::to_value(tests.of("backoff", &drill).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("format");
        let old: ProvenTest = serde_json::from_value(old).unwrap();
        assert_eq!(old.format, Format::Coding);
    }

    #[test]
    fn an_item_with_no_record_a_short_commit_or_changed_code_cant_run() {
        let empty = tempfile::tempdir().unwrap();
        let none = ProvenTests::in_folder(empty.path());
        assert_eq!(none.that_can_run("backoff", &item()), None);
        for commit in [None, Some("3f2c1ab"), Some("HEAD"), Some("--output=x")] {
            let mut item = item();
            item.head.source.lines_mut().unwrap().commit = commit.map(str::to_string);
            let (_folder, tests) = kept(&item);
            assert!(tests.of("backoff", &item).is_some());
            assert_eq!(tests.that_can_run("backoff", &item), None, "{commit:?}");
        }
        let mut changed = item();
        changed.head.state = Some(ItemState::Changed);
        let (_folder, tests) = kept(&changed);
        assert_eq!(tests.that_can_run("backoff", &changed), None);
    }

    #[test]
    fn a_command_with_a_hidden_character_is_never_kept() {
        for command in ["npm test\u{202e}", "npm\u{200b} test", "npm test\u{7}"] {
            let mut item = item();
            item.head.command = Some(command.to_string());
            let passed = Passed {
                command: command.to_string(),
                ..passed()
            };
            assert_eq!(ProvenTest::new("backoff", &item, passed), None);
        }
    }

    #[test]
    fn the_record_follows_the_code_only_from_an_item_it_knew() {
        let old = item();
        let mut new = old.clone();
        new.head.source.lines_mut().unwrap().commit = Some("b".repeat(40));
        let (_folder, tests) = kept(&old);
        tests.follow("backoff", &old, &new).unwrap();
        assert!(tests.that_can_run("backoff", &new).is_some());
        assert_eq!(tests.that_can_run("backoff", &old), None);
        let mut edited = new.clone();
        edited.head.command = Some("steal".to_string());
        tests.follow("backoff", &edited, &edited).unwrap();
        assert_eq!(tests.that_can_run("backoff", &edited), None);
    }
}
