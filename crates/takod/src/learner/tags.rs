use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::{fs, io};

use serde::Deserialize;
use tako_protocol::learner::WhereItShowsUp;
use tako_protocol::storage::RepoId;

use super::areas::AREAS_FILE;
use super::concepts::{Concept, Concepts, Key};
use super::level::Standing;
use super::{Learner, locked};
use crate::repos_with::repos_with;
use crate::trust::record::repo_folder;

pub type Tags = BTreeMap<String, Vec<String>>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tagged {
    pub commit: Option<String>,
    pub files: Tags,
}

#[derive(Debug, Deserialize)]
struct OnDisk {
    #[serde(default)]
    commit: Option<String>,
    #[serde(default)]
    files: BTreeMap<String, TaggedFile>,
}

#[derive(Debug, Deserialize)]
struct TaggedFile {
    #[serde(default)]
    concepts: Vec<String>,
}

pub struct NewTag {
    pub name: String,
    pub about: String,
    pub files: Vec<(RepoId, String)>,
}

pub fn read(home: &Path, repo: &RepoId) -> io::Result<Tagged> {
    let text = match fs::read_to_string(repo_folder(home, repo).join(AREAS_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Tagged::default()),
        Err(error) => return Err(error),
    };
    let on_disk: OnDisk = serde_json::from_str(&text)?;
    let files = on_disk.files.into_iter();
    let files = files
        .filter(|(_, own)| !own.concepts.is_empty())
        .map(|(file, own)| (file, own.concepts));
    Ok(Tagged {
        commit: on_disk.commit,
        files: files.collect(),
    })
}

pub fn read_or_none(home: &Path, repo: &RepoId) -> Tags {
    read(home, repo)
        .map(|tagged| tagged.files)
        .inspect_err(|error| tracing::warn!(%repo, %error, "can't read a repo's concepts"))
        .unwrap_or_default()
}

impl Learner {
    pub fn tag(&self, new: &NewTag) -> io::Result<String> {
        let _one_at_a_time = locked(&self.writing);
        let mut concepts = Concepts::read(&self.home)?;
        let before = concepts.concepts.len();
        let name = concepts.find_or_make(&new.name, &new.about);
        if concepts.concepts.len() > before {
            concepts.write(&self.home)?;
        }
        let mut by_repo: BTreeMap<&RepoId, Vec<&String>> = BTreeMap::new();
        for (repo, file) in &new.files {
            by_repo.entry(repo).or_default().push(file);
        }
        for (repo, files) in by_repo {
            let mut tagged = read(&self.home, repo)?;
            for file in files {
                let own = tagged.files.entry(file.clone()).or_default();
                if !own.iter().any(|tag| Key::of(tag) == Key::of(&name)) {
                    own.push(name.clone());
                }
            }
            self.write_areas(repo, &tagged)?;
        }
        Ok(name)
    }

    pub fn concepts_of(&self, repo: &RepoId, path: &str) -> Vec<String> {
        let concepts = Concepts::read_or_none(&self.home);
        let tags = read_or_none(&self.home, repo);
        let own = tags.iter().filter(|(file, _)| is_in(file, path));
        let mut names: Vec<String> = own
            .flat_map(|(_, tags)| tags)
            .map(|tag| {
                let known = concepts.find(tag);
                known.map_or_else(|| tag.clone(), |own| own.name.clone())
            })
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn shows_up_in(&self, concept: &str) -> Vec<WhereItShowsUp> {
        let keys = Concepts::read_or_none(&self.home).keys_of(concept);
        let mut places = Vec::new();
        for repo in repos_with(AREAS_FILE, &self.home) {
            let tags = read_or_none(&self.home, &repo).into_iter();
            let tagged =
                tags.filter(|(_, tags)| tags.iter().any(|tag| keys.contains(&Key::of(tag))));
            let mut logs = self.logs();
            let log = logs.of_repo(&repo);
            places.extend(tagged.map(|(path, _)| WhereItShowsUp {
                repo: repo.clone(),
                level: Standing::of(&log.of_file(&path)).level,
                path,
            }));
        }
        places.sort_by_key(|own| Reverse(own.level));
        places
    }

    pub fn nearest_concepts(&self, repos: &[RepoId], files: &[String], most: usize) -> Vec<String> {
        let concepts = Concepts::read_or_none(&self.home).concepts;
        let tags: Vec<Tags> = repos
            .iter()
            .map(|repo| read_or_none(&self.home, repo))
            .collect();
        let near = |own: &Concept| {
            let keys = own.keys();
            let tagged = tags.iter().flatten();
            tagged
                .filter(|(_, names)| names.iter().any(|tag| keys.contains(&Key::of(tag))))
                .map(|(file, _)| 1 + shared_folders(file, files))
                .max()
                .unwrap_or(0)
        };
        let mut ranked: Vec<(usize, String)> = concepts
            .iter()
            .map(|own| (near(own), own.name.clone()))
            .collect();
        ranked.sort_by(|one, other| other.0.cmp(&one.0).then_with(|| one.1.cmp(&other.1)));
        ranked.truncate(most);
        ranked.into_iter().map(|(_, name)| name).collect()
    }
}

pub fn is_in(file: &str, path: &str) -> bool {
    let path = path.trim_end_matches('/');
    let below = file.strip_prefix(path);
    path.is_empty() || below.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn shared_folders(file: &str, others: &[String]) -> usize {
    let parts = |path: &str| -> Vec<PathBuf> {
        let parts = Path::new(path).components();
        parts
            .filter(|part| matches!(part, Component::Normal(_)))
            .map(|part| PathBuf::from(part.as_os_str()))
            .collect()
    };
    let own = parts(file);
    let shared = |other: &String| {
        let other = parts(other);
        let same = own.iter().zip(&other).take_while(|(one, two)| one == two);
        same.count()
    };
    others.iter().map(shared).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: &str = "src/sync/client.ts";

    struct Setup {
        home: tempfile::TempDir,
        learner: Learner,
    }

    impl Setup {
        fn new() -> Setup {
            let home = tempfile::tempdir().unwrap();
            let learner = Learner::new(home.path());
            Setup { home, learner }
        }

        fn tag(&self, name: &str, files: &[&str]) -> String {
            let files = files.iter().map(|file| (repo(), file.to_string()));
            let new = NewTag {
                name: name.to_string(),
                about: String::new(),
                files: files.collect(),
            };
            self.learner.tag(&new).unwrap()
        }

        fn areas(&self) -> PathBuf {
            repo_folder(self.home.path(), &repo()).join(AREAS_FILE)
        }
    }

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    #[test]
    fn the_same_concept_tags_a_file_once() {
        let setup = Setup::new();
        assert_eq!(setup.tag("OAuth", &[CLIENT]), "OAuth");
        assert_eq!(setup.tag("o-auth", &[CLIENT, "src/login.ts"]), "OAuth");
        assert_eq!(setup.learner.concepts_of(&repo(), CLIENT), ["OAuth"]);
        assert_eq!(setup.learner.concepts_of(&repo(), "src/"), ["OAuth"]);
        assert_eq!(setup.learner.concepts_of(&repo(), "src/log"), [""; 0]);
    }

    #[test]
    fn the_numbers_of_a_file_leave_its_concepts() {
        let setup = Setup::new();
        setup.tag("retries", &[CLIENT]);
        setup.learner.write_numbers(&repo());
        assert_eq!(setup.learner.concepts_of(&repo(), CLIENT), ["retries"]);
    }

    #[test]
    fn a_file_you_broke_by_hand_stays_as_it_is() {
        let setup = Setup::new();
        setup.tag("retries", &[CLIENT]);
        fs::write(setup.areas(), "{ files:").unwrap();
        setup.learner.write_numbers(&repo());
        assert_eq!(fs::read_to_string(setup.areas()).unwrap(), "{ files:");
    }

    #[test]
    fn concepts_near_the_tasks_files_come_first() {
        let setup = Setup::new();
        setup.tag("billing", &["src/billing/invoice.ts"]);
        setup.tag("retries", &["src/sync/queue.ts"]);
        setup.tag("graphs", &[]);
        let near = setup
            .learner
            .nearest_concepts(&[repo()], &[CLIENT.to_string()], 2);
        assert_eq!(near, ["retries", "billing"]);
    }
}
