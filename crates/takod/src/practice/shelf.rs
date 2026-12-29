use std::io;
use std::path::{Path, PathBuf};

use tako_protocol::storage::{FileError, RepoId};

use super::item::{Item, Source};
use super::proven::ProvenTests;
use crate::trust::record::{create_folder, repo_folder};
use crate::yaml::file_error;
use crate::{atomic, numbered_file};

pub const PRACTICE: &str = "practice";
const MARKDOWN: &str = "md";

#[derive(Debug, Clone)]
pub struct Shelf {
    folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnTheShelf {
    pub path: PathBuf,
    pub item: Result<Item, FileError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub path: PathBuf,
    pub item: Item,
}

impl Shelf {
    pub fn of(home: &Path, repo: Option<&RepoId>) -> Shelf {
        let parent = repo.map_or_else(|| home.to_path_buf(), |repo| repo_folder(home, repo));
        Shelf {
            folder: parent.join(PRACTICE),
        }
    }

    pub fn put(&self, item: &Item) -> io::Result<PathBuf> {
        let text = item.text().map_err(io::Error::other)?;
        create_folder(&self.folder)?;
        let name = numbered_file::name_from(&item.question);
        numbered_file::create(&self.folder, &name, &text)
    }

    pub fn proven_tests(&self) -> ProvenTests {
        ProvenTests::in_folder(self.folder.parent().unwrap_or(&self.folder))
    }

    pub fn replace(&self, path: &Path, item: &Item) -> io::Result<()> {
        let text = item.text().map_err(io::Error::other)?;
        atomic::replace_file(path, text.as_bytes())
    }

    pub fn all(&self) -> io::Result<Vec<OnTheShelf>> {
        let entries = match std::fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
        let mut paths: Vec<PathBuf> = paths.filter(|path| is_an_item(path)).collect();
        paths.sort();
        Ok(paths.into_iter().map(read).collect())
    }

    pub fn named(&self, name: &str) -> io::Result<Option<Named>> {
        let mut all = self.all()?.into_iter();
        let own = all.find(|own| name_of(&own.path) == name);
        Ok(own.and_then(|OnTheShelf { path, item }| {
            Some(Named {
                name: name.to_string(),
                path,
                item: item.ok()?,
            })
        }))
    }

    pub fn active_like(&self, item: &Item) -> io::Result<Option<Item>> {
        let all = self.all()?.into_iter().filter_map(|own| own.item.ok());
        let mut active = all.filter(Item::is_active);
        Ok(active.find(|own| asks_the_same(own, item)))
    }
}

pub fn name_of(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn is_an_item(path: &Path) -> bool {
    let is_hidden = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'));
    !is_hidden && path.extension().is_some_and(|own| own == MARKDOWN)
}

fn read(path: PathBuf) -> OnTheShelf {
    let text = std::fs::read_to_string(&path);
    let text = text.map_err(|error| file_error(&path, error.to_string()));
    let item = text.and_then(|text| Item::read(&path, &text));
    OnTheShelf { path, item }
}

fn asks_the_same(one: &Item, other: &Item) -> bool {
    if one.question.to_lowercase() == other.question.to_lowercase() {
        return true;
    }
    if let (Source::Error(one), Source::Error(other)) = (&one.head.source, &other.head.source) {
        return one.error == other.error;
    }
    let lines = |item: &Item| item.head.source.lines().cloned();
    let (Some(one), Some(other)) = (lines(one), lines(other)) else {
        return false;
    };
    one.overlaps(&other)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::item::{ItemState, samples::why_a_key};
    use super::super::source_lines::SourceLines;
    use super::*;

    fn about(range: &str) -> Item {
        let lines = SourceLines::new("client.ts", range.parse().unwrap(), "send(key)");
        why_a_key(Source::Code(lines))
    }

    fn shelf(home: &Path) -> Shelf {
        let repo = RepoId("github.com/acme/api".to_string());
        Shelf::of(home, Some(&repo))
    }

    #[test]
    fn a_broken_file_leaves_the_others() {
        let home = tempfile::tempdir().unwrap();
        let shelf = shelf(home.path());
        assert_eq!(shelf.all().unwrap(), []);
        let path = shelf.put(&about("1-2")).unwrap();
        assert!(path.ends_with("practice/why-does-the-retry-send-a.md"));
        fs::write(path.with_file_name("broken.md"), "Why?\n").unwrap();
        fs::write(path.with_file_name("reviews.jsonl"), "{}\n").unwrap();
        let all = shelf.all().unwrap();
        assert_eq!(all.len(), 2);
        assert!(all[0].item.is_err());
        assert_eq!(all[1].item, Ok(about("1-2")));
    }

    #[test]
    fn only_an_active_item_stops_another_one_about_the_same_lines() {
        let home = tempfile::tempdir().unwrap();
        let shelf = shelf(home.path());
        let new = Item {
            question: "What does the server do with the key?".to_string(),
            ..about("2-6")
        };
        let mut flagged = about("1-5");
        flagged.head.state = Some(ItemState::Flagged);
        shelf.put(&flagged).unwrap();
        assert_eq!(shelf.active_like(&new).unwrap(), None);
        shelf.put(&about("1-5")).unwrap();
        assert_eq!(shelf.active_like(&new).unwrap(), Some(about("1-5")));
    }
}
