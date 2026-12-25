use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;

use super::changes::IndexOfACommit;
use super::fields::{self, Fields};
use super::{Extra, Git, GitError};

const GENERATED: [&str; 3] = ["-z", "--stdin", "linguist-generated"];

pub fn marked_generated<'a>(
    git: &Git,
    worktree: &Path,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeMap<String, bool>, GitError> {
    marked(git, worktree, &["check-attr"], &[], paths)
}

pub fn marked_generated_in<'a>(
    git: &Git,
    folder: &Path,
    commit: &str,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeMap<String, bool>, GitError> {
    let index = IndexOfACommit::read(git, folder, commit)?;
    marked(
        git,
        folder,
        &["check-attr", "--cached"],
        &index.env(),
        paths,
    )
}

fn marked<'a>(
    git: &Git,
    folder: &Path,
    command: &[&str],
    env: &[(&str, &OsStr)],
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeMap<String, bool>, GitError> {
    let extra = Extra {
        env,
        input: Some(fields::joined(paths)),
        ..Extra::default()
    };
    let printed = git.read_with(folder, &[command, &GENERATED].concat(), extra)?;
    let mut fields = Fields::new(&printed);
    let mut marked = BTreeMap::new();
    while let (Some(path), Some(_), Some(value)) = (fields.next(), fields.next(), fields.next()) {
        if let Some(is_generated) = is_generated(&value) {
            marked.insert(path, is_generated);
        }
    }
    Ok(marked)
}

fn is_generated(value: &str) -> Option<bool> {
    match value {
        "set" | "true" => Some(true),
        "unset" | "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    #[test]
    fn gives_only_the_files_an_attribute_marks() {
        let repo = TestRepo::with_a_commit();
        repo.write(
            ".gitattributes",
            "*.pb.go linguist-generated\n*.gen.ts linguist-generated=true\nby-hand.* -linguist-generated\nold.* linguist-generated=false\n",
        );
        let paths = [
            "api/a.pb.go",
            "new\nline.gen.ts",
            "by-hand.pb.go",
            "old.gen.ts",
            "main.go",
        ];
        let marked = marked_generated(&test_repo::git(), repo.path(), paths).unwrap();
        let expected = [
            ("api/a.pb.go", true),
            ("by-hand.pb.go", false),
            ("new\nline.gen.ts", true),
            ("old.gen.ts", false),
        ];
        assert_eq!(
            marked,
            expected.map(|(path, is)| (path.to_string(), is)).into()
        );
    }

    #[test]
    fn a_commit_has_its_own_marks() {
        let repo = TestRepo::with_a_commit();
        repo.write(".gitattributes", "*.pb.go linguist-generated\n");
        repo.commit("Marks");
        repo.write(".gitattributes", "*.ts linguist-generated\n");
        let marked = |commit: &str| {
            let paths = ["a.pb.go", "a.ts"];
            let marked = marked_generated_in(&test_repo::git(), repo.path(), commit, paths);
            marked.unwrap().into_keys().collect::<Vec<_>>()
        };
        assert_eq!(marked("HEAD"), ["a.pb.go"]);
        assert!(marked("HEAD~1").is_empty());
    }
}
