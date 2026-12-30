use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;

use super::BRANCH_PREFIX;
use super::reading::{File, Reading};
use super::story_inputs::StoryInputs;
use crate::atomic;
use crate::git::hooks::Hooks;
use crate::git::{Git, GitError, LOCAL_LIMIT, changes};
use crate::layout::FOLDER_MODE;
use crate::sessions::SESSIONS;
use crate::story::StoryFile;
use crate::yaml;

const REFERENCES: &str = "refs/tako/merged";
const FOLDER: &str = "merged";
const BASE: &str = "base";
pub const LAST: &str = "last";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedWork {
    pub folder: PathBuf,
    pub commit: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct SavedStory {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    story_file: Option<StoryFile>,
    #[serde(default)]
    generated: BTreeSet<String>,
    #[serde(default)]
    users: BTreeMap<String, usize>,
}

pub fn story_path(home: &Path, session: &SessionId, arm: &ArmId) -> PathBuf {
    let session_folder = home.join(SESSIONS).join(&session.0);
    session_folder.join(FOLDER).join(format!("{arm}.yaml"))
}

pub fn save_story(path: &Path, inputs: &StoryInputs) -> io::Result<()> {
    let saved = SavedStory {
        story_file: inputs.story_file.clone(),
        generated: inputs.generated.clone(),
        users: inputs.names.users.clone(),
    };
    if let Some(folder) = path.parent() {
        DirBuilder::new()
            .recursive(true)
            .mode(FOLDER_MODE)
            .create(folder)?;
    }
    let text = serde_saphyr::to_string(&saved).map_err(io::Error::other)?;
    atomic::replace_file(path, text.as_bytes())
}

pub fn read_story(path: &Path) -> StoryInputs {
    let saved = fs::read_to_string(path)
        .inspect_err(
            |error| tracing::warn!(%error, path = %path.display(), "can't read a merged story"),
        )
        .ok()
        .and_then(|text| {
            yaml::parse::<SavedStory>(path, &text)
                .inspect_err(|error| tracing::warn!(message = error.message, path = %path.display(), "can't parse a merged story"))
                .ok()
        })
        .unwrap_or_default();
    StoryInputs::saved(saved.story_file, saved.generated, saved.users)
}

pub fn read(git: &Git, base: &str, merged: &CommittedWork) -> Result<Reading, GitError> {
    let changes = changes::between(git, &merged.folder, base, &merged.commit)?;
    let files = changes.into_iter().map(|change| {
        let path = change.path.clone();
        let on_disk = None;
        (path, File { change, on_disk })
    });
    Ok(Reading {
        head: merged.commit.clone(),
        files: files.collect(),
        ..Reading::default()
    })
}

pub fn keep_commits(
    git: &Git,
    folder: &Path,
    branch: &str,
    base: &str,
    commit: &str,
) -> Result<(), GitError> {
    let git = git.with_hooks(Hooks::Off, folder)?;
    for (name, kept) in [(BASE, base), (LAST, commit)] {
        let reference = format!("{REFERENCES}/{branch}/{name}");
        git.write(folder, &["update-ref", &reference, kept], LOCAL_LIMIT)?;
    }
    Ok(())
}

pub fn forget_commits_of(git: &Git, folder: &Path, session: &SessionId) -> Result<(), GitError> {
    let of_the_session = format!("{REFERENCES}/{BRANCH_PREFIX}/{session}/");
    let list = ["for-each-ref", "--format=%(refname)", &of_the_session];
    let git = git.with_hooks(Hooks::Off, folder)?;
    for reference in git.read_lines(folder, &list)?.unwrap_or_default() {
        git.write(folder, &["update-ref", "-d", &reference], LOCAL_LIMIT)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    #[test]
    fn a_saved_story_comes_back() {
        let home = tempfile::tempdir().unwrap();
        let path = story_path(home.path(), &SessionId("api".into()), &ArmId("w-1".into()));
        let inputs = StoryInputs::saved(
            Some(StoryFile::default()),
            BTreeSet::from(["schema.rs".to_string()]),
            BTreeMap::from([("client.rs".to_string(), 3)]),
        );
        save_story(&path, &inputs).unwrap();
        let read = read_story(&path);
        assert_eq!(read.story_file, inputs.story_file);
        assert_eq!(read.generated, inputs.generated);
        assert_eq!(read.names.users, inputs.names.users);
    }

    #[test]
    fn a_story_that_cant_be_read_is_empty() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("writer-1.yaml");
        assert_eq!(read_story(&path).story_file, None);
        fs::write(&path, "generated: 3\n").unwrap();
        assert!(read_story(&path).generated.is_empty());
    }

    #[test]
    fn a_session_forgets_only_its_own_commits() {
        let repo = TestRepo::with_a_commit();
        let (git, head) = (test_repo::git(), repo.git(&["rev-parse", "HEAD"]));
        for branch in ["tako/api/w-1", "tako/api-2/w-1"] {
            keep_commits(&git, repo.path(), branch, &head, &head).unwrap();
        }
        forget_commits_of(&git, repo.path(), &SessionId("api".into())).unwrap();
        let left = repo.git(&["for-each-ref", "--format=%(refname)", REFERENCES]);
        assert_eq!(
            left.lines().collect::<Vec<_>>(),
            [
                "refs/tako/merged/tako/api-2/w-1/base",
                "refs/tako/merged/tako/api-2/w-1/last"
            ]
        );
    }
}
