use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use tako_protocol::worktree::FileStatus;

use super::MAX_FILES;
use super::file_diff::MAX_FILE_BYTES;
use super::handoffs::{self, STORY_FILE};
use super::reading::{OnDisk, Reading};
use super::story_names::{self, Span, StoryNames};
use crate::git::objects::{self, TextLimits};
use crate::git::{Git, attributes};
use crate::story::StoryFile;
use crate::story::shown_last::says_generated;

const FIRST_BYTES: u64 = 4 * 1024;
const PLAIN_MODES: [&str; 2] = ["100644", "100755"];
const TEXTS_IN_COMMITS: TextLimits = TextLimits {
    file: MAX_FILE_BYTES,
    total: 50_000_000,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoryInputs {
    pub story_file: Option<StoryFile>,
    pub generated: BTreeSet<String>,
    pub names: StoryNames,
    file_on_disk: Option<OnDisk>,
    say_generated: BTreeSet<String>,
}

impl StoryInputs {
    pub fn saved(
        story_file: Option<StoryFile>,
        generated: BTreeSet<String>,
        users: BTreeMap<String, usize>,
    ) -> StoryInputs {
        StoryInputs {
            story_file,
            generated,
            names: StoryNames::with_users(users),
            ..StoryInputs::default()
        }
    }
}

pub struct Before<'a> {
    pub reading: &'a Reading,
    pub inputs: &'a StoryInputs,
}

pub fn read(
    git: &Git,
    worktree: &Path,
    base: &str,
    reading: &Reading,
    before: Option<&Before>,
    known_values: &[String],
) -> StoryInputs {
    let file_on_disk = OnDisk::of(&worktree.join(STORY_FILE));
    let story_file = match before {
        Some(before) if before.inputs.file_on_disk == file_on_disk => {
            before.inputs.story_file.clone()
        }
        _ => file_on_disk.and_then(|_| read_story_file(worktree, known_values)),
    };
    StoryInputs {
        story_file,
        file_on_disk,
        ..with_no_story_file(git, worktree, base, reading, before)
    }
}

pub fn with_no_story_file(
    git: &Git,
    folder: &Path,
    base: &str,
    reading: &Reading,
    before: Option<&Before>,
) -> StoryInputs {
    let (generated, say_generated) = match before {
        Some(before) if before.reading == reading => (
            before.inputs.generated.clone(),
            before.inputs.say_generated.clone(),
        ),
        _ => generated_files(git, folder, reading, before),
    };
    StoryInputs {
        generated,
        names: story_names::read(git, folder, base, reading, before),
        say_generated,
        ..StoryInputs::default()
    }
}

pub fn in_commits(
    git: &Git,
    folder: &Path,
    base: &str,
    commit: &str,
    reading: &Reading,
    before: Option<&Before>,
) -> StoryInputs {
    if let Some(before) = before.filter(|before| before.reading == reading) {
        return before.inputs.clone();
    }
    let paths: Vec<&str> = files_with_text(reading).take(MAX_FILES).collect();
    let texts = objects::texts(git, folder, commit, &paths, TEXTS_IN_COMMITS)
        .inspect_err(|error| tracing::warn!(%error, "can't read the files of a pull request"))
        .unwrap_or_default();
    let texts: BTreeMap<String, String> = texts
        .into_iter()
        .filter_map(|(path, bytes)| Some((path, String::from_utf8(bytes).ok()?)))
        .collect();
    let say_generated = texts
        .iter()
        .filter(|(_, text)| says_generated(start_of(text)))
        .map(|(path, _)| path.clone())
        .collect();
    let marked = attributes::marked_generated_in(git, folder, commit, paths)
        .inspect_err(|error| tracing::warn!(%error, "can't read the git attributes of a commit"))
        .unwrap_or_default();
    let span = Span {
        base,
        until: Some(commit),
    };
    StoryInputs {
        generated: with_marks(&say_generated, marked),
        names: story_names::in_commits(git, folder, span, reading, &texts),
        say_generated,
        ..StoryInputs::default()
    }
}

fn files_with_text(reading: &Reading) -> impl Iterator<Item = &str> {
    reading
        .files
        .iter()
        .filter(|(_, file)| PLAIN_MODES.contains(&file.change.modes.new.as_str()))
        .filter(|(_, file)| file.change.status != FileStatus::Deleted)
        .map(|(path, _)| path.as_str())
}

fn start_of(text: &str) -> &str {
    let most = usize::try_from(FIRST_BYTES).unwrap_or(usize::MAX);
    &text[..text.floor_char_boundary(most)]
}

fn with_marks(
    say_generated: &BTreeSet<String>,
    marked: BTreeMap<String, bool>,
) -> BTreeSet<String> {
    let mut generated = say_generated.clone();
    for (path, is_generated) in marked {
        if is_generated {
            generated.insert(path);
        } else {
            generated.remove(&path);
        }
    }
    generated
}

fn read_story_file(worktree: &Path, known_values: &[String]) -> Option<StoryFile> {
    let path = worktree.join(STORY_FILE);
    let bytes = handoffs::read_story_file(worktree)
        .inspect_err(
            |error| tracing::warn!(%error, path = %path.display(), "can't read a story file"),
        )
        .ok()??;
    StoryFile::parse(&path, &bytes, known_values)
        .inspect_err(|error| {
            let message = tako_redact::redact(&error.message, known_values);
            tracing::warn!(message, path = %path.display(), "can't use a story file");
        })
        .ok()
}

fn generated_files(
    git: &Git,
    worktree: &Path,
    reading: &Reading,
    before: Option<&Before>,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let paths: Vec<&str> = reading.files.keys().map(String::as_str).collect();
    let paths = &paths[..paths.len().min(MAX_FILES)];
    if paths.is_empty() {
        return Default::default();
    }
    let say_generated: BTreeSet<String> = paths
        .iter()
        .filter(|path| file_says_generated(worktree, reading, before, path))
        .map(ToString::to_string)
        .collect();
    let marked = attributes::marked_generated(git, worktree, paths.iter().copied())
        .inspect_err(
            |error| tracing::warn!(%error, worktree = %worktree.display(), "can't read git attributes"),
        )
        .unwrap_or_default();
    (with_marks(&say_generated, marked), say_generated)
}

fn file_says_generated(
    worktree: &Path,
    reading: &Reading,
    before: Option<&Before>,
    path: &str,
) -> bool {
    let file = reading.files.get(path);
    let is_a_file = file
        .and_then(|file| file.on_disk)
        .is_some_and(OnDisk::is_file);
    let unchanged = before.filter(|before| before.reading.files.get(path) == file);
    match unchanged {
        Some(before) => before.inputs.say_generated.contains(path),
        None => {
            is_a_file && first_text(&worktree.join(path)).is_ok_and(|text| says_generated(&text))
        }
    }
}

fn first_text(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?
        .take(FIRST_BYTES)
        .read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::super::merged::{self, CommittedWork};
    use super::super::reading;
    use super::super::test_worktree::TestWorktree;
    use super::*;
    use crate::git::test_repo::{self, TestRepo};
    use crate::story::samples::story_file;

    struct Read {
        reading: Reading,
        inputs: StoryInputs,
    }

    fn read_after(setup: &TestWorktree, before: Option<&Read>) -> Read {
        let git = setup.takods_git();
        let reading = reading::read(&git, setup.path(), &setup.removal.base).unwrap();
        let before = before.map(|before| Before {
            reading: &before.reading,
            inputs: &before.inputs,
        });
        let base = &setup.removal.base;
        let inputs = read(&git, setup.path(), base, &reading, before.as_ref(), &[]);
        Read { reading, inputs }
    }

    fn generated(read: &Read) -> Vec<&str> {
        read.inputs.generated.iter().map(String::as_str).collect()
    }

    #[test]
    fn a_story_file_is_read_and_read_again_after_a_change() {
        let setup = TestWorktree::new();
        let first = read_after(&setup, None);
        assert_eq!(first.inputs.story_file, None);
        setup.write(STORY_FILE, "main: [a.rs]\n");
        let second = read_after(&setup, Some(&first));
        assert_eq!(second.reading, first.reading);
        assert_eq!(second.inputs.story_file, Some(story_file("main: [a.rs]")));
        setup.write(STORY_FILE, "main: [\n");
        let third = read_after(&setup, Some(&second));
        assert_eq!(third.inputs.story_file, None);
        setup.write(STORY_FILE, "main: [b.rs]\n");
        fs::remove_file(setup.path().join(STORY_FILE)).unwrap();
        assert_eq!(read_after(&setup, Some(&third)).inputs.story_file, None);
    }

    #[test]
    fn a_story_file_that_is_a_link_isnt_read() {
        let setup = TestWorktree::new();
        setup.write("real.yaml", "main: [a.rs]\n");
        symlink("../../real.yaml", setup.path().join(STORY_FILE)).unwrap();
        assert_eq!(read_after(&setup, None).inputs.story_file, None);
    }

    #[test]
    fn a_file_is_generated_when_it_or_an_attribute_says_so() {
        let setup = TestWorktree::new();
        setup.write("says.rs", "// Generated by a tool\n");
        setup.write("by-hand.rs", "// Not generated\n");
        setup.write("marked.rs", "fn main() {}\n");
        setup.write("plain.rs", "fn main() {}\n");
        symlink("says.rs", setup.path().join("link.rs")).unwrap();
        let first = read_after(&setup, None);
        assert_eq!(generated(&first), ["by-hand.rs", "says.rs"]);
        let marks = "\n\n\n\n\nmarked.rs linguist-generated\nby-hand.rs -linguist-generated\n";
        setup.write(".gitattributes", marks);
        let second = read_after(&setup, Some(&first));
        assert_eq!(generated(&second), ["marked.rs", "says.rs"]);
        setup.write(".gitattributes", "\n");
        let third = read_after(&setup, Some(&second));
        assert_eq!(generated(&third), ["by-hand.rs", "says.rs"]);
        setup.write("says.rs", "// Written by you\n");
        fs::remove_file(setup.path().join("by-hand.rs")).unwrap();
        assert!(generated(&read_after(&setup, Some(&third))).is_empty());
    }

    #[test]
    fn a_change_between_commits_has_the_same_inputs_with_no_folder() {
        let repo = TestRepo::with_a_commit();
        repo.write("client.rs", "fn send() {}\n");
        repo.write("gone.rs", "fn gone() {}\n");
        let base = repo.commit("Second");
        repo.write("client.rs", "fn send() {}\nfn retry() {}\n");
        repo.write("index.rs", "fn main() { retry(); }\n");
        repo.write("says.rs", "// Generated by a tool\n");
        repo.write("marked.rs", "fn main() {}\n");
        repo.write(".gitattributes", "\n\n\n\n\nmarked.rs linguist-generated\n");
        repo.write(STORY_FILE, "main: [index.rs]\n");
        fs::remove_file(repo.path().join("gone.rs")).unwrap();
        symlink("says.rs", repo.path().join("link.rs")).unwrap();
        let commit = repo.commit("Third");
        repo.git(&["checkout", "-q", &base]);
        let git = test_repo::git();
        let work = CommittedWork {
            folder: repo.path().to_path_buf(),
            commit: commit.clone(),
        };
        let reading = merged::read(&git, &base, &work).unwrap();
        let inputs = in_commits(&git, repo.path(), &base, &commit, &reading, None);
        let generated: Vec<&String> = inputs.generated.iter().collect();
        assert_eq!(generated, ["marked.rs", "says.rs"]);
        let users: Vec<(&str, usize)> = inputs
            .names
            .users
            .iter()
            .map(|(path, users)| (path.as_str(), *users))
            .collect();
        assert_eq!(users, [("client.rs", 1)]);
        assert_eq!(inputs.story_file, None);
    }

    #[test]
    fn a_worktree_that_is_gone_has_no_inputs() {
        let setup = TestWorktree::new();
        fs::remove_dir_all(setup.path()).unwrap();
        assert_eq!(read_after(&setup, None).inputs, StoryInputs::default());
    }
}
