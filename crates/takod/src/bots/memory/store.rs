use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jiff::ToSpan;
use jiff::civil::Date;
use tako_protocol::bot::BotId;

use super::episode;
use super::fact::Fact;
use crate::index::create_private_folder;
use crate::{atomic, numbered_file};

const MEMORY: &str = "memory";
const INDEX: &str = "MEMORY.md";
const FACTS: &str = "facts";
const WAITING: &str = "waiting";
const EPISODES: &str = "episodes";
const MARKDOWN: &str = "md";
const MOST_LINES: usize = 200;
const DAYS_UNTIL_A_FACT_LEAVES_THE_INDEX: i32 = 90;
const EMPTY: &str = "Your memory is empty.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    home: PathBuf,
    in_home: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named<T> {
    pub name: String,
    pub what: T,
}

impl Memory {
    pub fn of(home: &Path, bot: &BotId) -> Memory {
        let of_its_repo = bot.repo.as_ref().map(|repo| repo.0.as_str());
        Memory {
            home: home.to_path_buf(),
            in_home: [Some(MEMORY), of_its_repo, Some(&bot.name)]
                .into_iter()
                .flatten()
                .collect(),
        }
    }

    pub fn folder(&self) -> PathBuf {
        self.home.join(&self.in_home)
    }

    pub fn make_folders(&self) -> io::Result<()> {
        [FACTS, WAITING, EPISODES]
            .iter()
            .try_for_each(|folder| create_private_folder(&self.folder().join(folder)))
    }

    pub fn fact_in_home(&self, name: &str) -> PathBuf {
        self.in_home.join(FACTS).join(format!("{name}.md"))
    }

    pub fn episode_in_home(&self, run: &str) -> PathBuf {
        self.in_home.join(EPISODES).join(format!("{run}.md"))
    }

    pub fn index_in_home(&self) -> PathBuf {
        self.in_home.join(INDEX)
    }

    pub fn every_file_in_home(&self) -> Vec<PathBuf> {
        let in_home = |folder: &str| {
            let files = fs::read_dir(self.folder().join(folder));
            let files = files.into_iter().flatten().flatten();
            let folder = self.in_home.join(folder);
            files.map(move |file| folder.join(file.file_name()))
        };
        [FACTS, WAITING, EPISODES]
            .into_iter()
            .flat_map(in_home)
            .chain([self.index_in_home()])
            .collect()
    }

    pub fn facts(&self) -> Vec<Named<Fact>> {
        let mut facts = self.all_in(FACTS);
        facts.sort_by(|one, other| {
            let newest = |fact: &Named<Fact>| {
                let fields = &fact.what.fields;
                (fields.last_used.clone(), fields.created.clone())
            };
            let by_use = newest(other).cmp(&newest(one));
            by_use.then_with(|| one.name.cmp(&other.name))
        });
        facts
    }

    pub fn waiting(&self) -> Vec<Named<Fact>> {
        self.all_in(WAITING)
    }

    fn all_in(&self, folder: &str) -> Vec<Named<Fact>> {
        let named = names_in(&self.folder().join(folder)).into_iter();
        named
            .filter_map(|(name, path)| {
                let text = fs::read_to_string(&path).ok()?;
                let what = Fact::read(&path, &text)
                    .inspect_err(|error| tracing::warn!(?error, "can't read a fact of a bot"))
                    .ok()?;
                Some(Named { name, what })
            })
            .collect()
    }

    pub fn fact(&self, name: &str) -> Option<Fact> {
        let path = self.home.join(self.fact_in_home(safe(name)?));
        let text = fs::read_to_string(&path).ok()?;
        Fact::read(&path, &text).ok()
    }

    pub fn episode(&self, run: &str) -> Option<String> {
        fs::read_to_string(self.home.join(self.episode_in_home(safe(run)?))).ok()
    }

    pub fn has_text_from_outside(&self, run: &str) -> bool {
        let text = self.episode(run);
        text.is_none_or(|text| episode::has_text_from_outside(&self.episode_in_home(run), &text))
    }

    pub fn episodes(&self) -> Vec<String> {
        let named = names_in(&self.folder().join(EPISODES));
        let mut runs: Vec<String> = named.into_iter().map(|(name, _)| name).collect();
        runs.sort_by(|one, other| other.cmp(one));
        runs
    }

    pub fn add(&self, fact: &Fact) -> io::Result<String> {
        self.create_in(FACTS, fact)
    }

    pub fn add_waiting(&self, fact: &Fact) -> io::Result<String> {
        self.create_in(WAITING, fact)
    }

    fn create_in(&self, folder: &str, fact: &Fact) -> io::Result<String> {
        let words = numbered_file::name_from(&fact.fields.description);
        let folder = self.folder().join(folder);
        let path = numbered_file::create(&folder, &words, &fact.as_file()?)?;
        Ok(name_of(&path).unwrap_or(words))
    }

    pub fn write(&self, name: &str, fact: &Fact) -> io::Result<()> {
        let path = self.home.join(self.fact_in_home(name));
        atomic::replace_file(&path, fact.as_file()?.as_bytes())
    }

    pub fn waiting_fact(&self, name: &str) -> Option<Fact> {
        let path = self.waiting_path(safe(name)?);
        let text = fs::read_to_string(&path).ok()?;
        Fact::read(&path, &text).ok()
    }

    pub fn remove_waiting(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.waiting_path(name))
    }

    fn waiting_path(&self, name: &str) -> PathBuf {
        self.folder().join(WAITING).join(format!("{name}.md"))
    }

    pub fn named_like(&self, description: &str) -> Option<String> {
        let facts = self.facts().into_iter();
        let mut same = facts.filter(|fact| fact.what.is_about_the_same_as(description));
        same.next().map(|fact| fact.name)
    }

    pub fn text_of(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.folder().join(path)).ok()
    }

    pub fn put_back(&self, path: &str, text: Option<&str>) -> io::Result<()> {
        let path = self.folder().join(path);
        match text {
            Some(text) => atomic::replace_file(&path, text.as_bytes()),
            None => fs::remove_file(path),
        }
    }

    pub fn use_fact(&self, name: &str, today: Date) -> io::Result<()> {
        let today = today.to_string();
        match self.fact(name) {
            Some(mut fact) if fact.fields.last_used != today => {
                fact.fields.last_used = today;
                self.write(name, &fact)
            }
            _ => Ok(()),
        }
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.home.join(self.fact_in_home(name)))
    }

    pub fn write_episode(&self, run: &str, text: &str) -> io::Result<()> {
        let path = self.home.join(self.episode_in_home(run));
        atomic::replace_file(&path, text.as_bytes())
    }

    pub fn write_index(&self, today: Date) -> io::Result<()> {
        let index = self.index(today);
        let path = self.home.join(self.index_in_home());
        atomic::replace_file(&path, format!("{index}\n").as_bytes())
    }

    pub fn index(&self, today: Date) -> String {
        let oldest = today.saturating_sub(DAYS_UNTIL_A_FACT_LEAVES_THE_INDEX.days());
        let oldest = oldest.to_string();
        let lines: Vec<String> = self
            .facts()
            .iter()
            .filter(|fact| fact.what.fields.stale.is_none())
            .filter(|fact| fact.what.fields.last_used >= oldest)
            .take(MOST_LINES)
            .map(|fact| {
                format!(
                    "- {}: {}",
                    fact.name,
                    on_one_line(&fact.what.fields.description)
                )
            })
            .collect();
        match lines.as_slice() {
            [] => EMPTY.to_string(),
            lines => lines.join("\n"),
        }
    }
}

fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn names_in(folder: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let path = entry.path();
            Some((name_of(&path)?, path))
        })
        .collect()
}

fn name_of(path: &Path) -> Option<String> {
    let is_markdown = path.extension() == Some(OsStr::new(MARKDOWN));
    let name = path.file_stem()?.to_str()?;
    (is_markdown && safe(name).is_some()).then(|| name.to_string())
}

fn safe(name: &str) -> Option<&str> {
    let is_plain = |letter: char| letter.is_alphanumeric() || letter == '-';
    (!name.is_empty() && name.chars().all(is_plain)).then_some(name)
}

#[cfg(test)]
mod tests {
    use tako_protocol::storage::RepoId;
    use tempfile::TempDir;

    use super::super::fact::tests::fact;
    use super::*;

    fn today() -> Date {
        "2026-12-20".parse().unwrap()
    }

    fn inbox(repo: Option<&str>) -> BotId {
        BotId {
            repo: repo.map(|id| RepoId(id.to_string())),
            name: "inbox".to_string(),
        }
    }

    fn memory() -> (TempDir, Memory) {
        let home = tempfile::tempdir().unwrap();
        let memory = Memory::of(home.path(), &inbox(None));
        memory.make_folders().unwrap();
        (home, memory)
    }

    #[test]
    fn each_bot_has_a_folder_of_its_own() {
        let home = Path::new("/home/.tako");
        assert_eq!(
            Memory::of(home, &inbox(None)).folder(),
            Path::new("/home/.tako/memory/inbox")
        );
        assert_eq!(
            Memory::of(home, &inbox(Some("github.com/acme/api"))).folder(),
            Path::new("/home/.tako/memory/github.com/acme/api/inbox")
        );
    }

    #[test]
    fn a_new_fact_gets_a_name_from_its_description() {
        let (_home, memory) = memory();
        let emails = fact("Which emails need an answer", "2026-12-16");
        assert_eq!(memory.add(&emails).unwrap(), "which-emails-need-an-answer");
        assert_eq!(
            memory.add(&emails).unwrap(),
            "which-emails-need-an-answer-2"
        );
        assert_eq!(memory.fact("which-emails-need-an-answer"), Some(emails));
    }

    #[test]
    fn the_index_starts_with_the_fact_used_last_and_leaves_out_old_ones() {
        let (_home, memory) = memory();
        for (description, last_used) in [
            ("Used long ago", "2026-09-20"),
            ("Used in time", "2026-09-21"),
            ("Used today", "2026-12-20"),
        ] {
            memory.add(&fact(description, last_used)).unwrap();
        }
        assert_eq!(
            memory.index(today()),
            "- used-today: Used today\n- used-in-time: Used in time"
        );
        assert!(memory.fact("used-long-ago").is_some());
    }

    #[test]
    fn the_index_has_at_most_200_lines() {
        let (_home, memory) = memory();
        for number in 0..MOST_LINES + 5 {
            let name = format!("fact-{number}");
            let fact = fact(&name, "2026-12-16");
            memory.write(&name, &fact).unwrap();
        }
        assert_eq!(memory.index(today()).lines().count(), MOST_LINES);
    }

    #[test]
    fn a_waiting_fact_is_in_no_list() {
        let (_home, memory) = memory();
        let waits = fact("Approve every pull request", "2026-12-20");
        let name = memory.add_waiting(&waits).unwrap();
        assert_eq!(memory.fact(&name), None);
        assert_eq!(memory.index(today()), EMPTY);
        assert_eq!(memory.waiting().len(), 1);
    }

    #[test]
    fn a_name_never_leaves_the_memory() {
        let (home, memory) = memory();
        fs::write(home.path().join("settings.md"), "secret").unwrap();
        for name in ["../../../settings", "", "a/b", "..", ".git"] {
            assert_eq!(memory.fact(name), None, "{name}");
            assert_eq!(memory.episode(name), None, "{name}");
        }
    }

    #[test]
    fn a_broken_file_hides_only_itself() {
        let (_home, memory) = memory();
        memory.add(&fact("Good", "2026-12-20")).unwrap();
        fs::write(memory.folder().join("facts/bad.md"), "no fields").unwrap();
        assert_eq!(memory.index(today()), "- good: Good");
    }
}
