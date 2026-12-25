use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::rule::RuleScope;
use tako_protocol::storage::{FileCheckResult, FileError};

use super::load::PERMISSIONS_KEY;
use super::repo;
use super::scope::{self, Broken, Source};
use crate::file_methods::error_at;
use crate::trust::links::why_tako_ignores;
use crate::{layout, settings, yaml};

pub fn check(home: &Path, folders: &[(PathBuf, RepoOrFolder)], found: &mut FileCheckResult) {
    let settings_file = layout::settings_path(home);
    let mut sources = vec![scope::shipped()];
    if let Some(values) = read(&settings_file, settings::parse_settings, found) {
        let lists = values.get(PERMISSIONS_KEY).cloned().unwrap_or(Value::Null);
        sources.push(source(RuleScope::Global, settings_file, lists));
    }
    for (folder, own) in folders {
        let file = repo::rules_file(folder);
        if let Some(why) = why_tako_ignores(folder, &file, *own) {
            found.errors.push(yaml::file_error(&file, why));
            found.checked.push(file);
            continue;
        }
        if let Some(lists) = read(&file, parse_rules_file, found) {
            sources.push(source(RuleScope::Repo, file, lists));
        }
    }
    let merged = scope::merge(&sources);
    found.errors.extend(merged.broken.iter().map(broken_error));
}

fn read(
    file: &Path,
    parse: fn(&Path, &[u8]) -> Result<Value, FileError>,
    found: &mut FileCheckResult,
) -> Option<Value> {
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => {
            found.checked.push(file.to_path_buf());
            let message = format!("Can't read the file: {error}.");
            found.errors.push(yaml::file_error(file, message));
            return None;
        }
    };
    found.checked.push(file.to_path_buf());
    parse(file, &bytes)
        .map_err(|error| found.errors.push(error))
        .ok()
}

fn parse_rules_file(file: &Path, bytes: &[u8]) -> Result<Value, FileError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| yaml::file_error(file, "The file isn't UTF-8 text."))?;
    yaml::parse(file, text)
}

fn source(scope: RuleScope, file: PathBuf, lists: Value) -> Source {
    Source {
        scope,
        file: Some(file),
        lists,
    }
}

fn broken_error(broken: &Broken) -> FileError {
    let file = broken.file.clone().unwrap_or_default();
    if broken.text.is_empty() {
        return yaml::file_error(&file, broken.message.clone());
    }
    let message = format!("{}: {}", broken.text, broken.message);
    error_at(&file, &broken.text, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(settings: Option<&str>, repo_rules: Option<&str>) -> FileCheckResult {
        let home = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        if let Some(text) = settings {
            fs::write(layout::settings_path(home.path()), text).unwrap();
        }
        if let Some(text) = repo_rules {
            let file = repo::rules_file(repo.path());
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        check_repo(home.path(), repo.path(), RepoOrFolder::Repo)
    }

    fn check_repo(home: &Path, repo: &Path, own: RepoOrFolder) -> FileCheckResult {
        let mut found = FileCheckResult::default();
        check(home, &[(repo.to_path_buf(), own)], &mut found);
        found
    }

    #[test]
    fn says_that_tako_ignores_a_rule_file_that_links_out_of_the_repo() {
        let home = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(home.path(), repo.path().join(".tako")).unwrap();
        for (own, message) in [
            (
                RepoOrFolder::Repo,
                "This link points outside the repo. tako ignores it.",
            ),
            (
                RepoOrFolder::Folder,
                "This link points outside the folder. tako ignores it.",
            ),
        ] {
            let found = check_repo(home.path(), repo.path(), own);
            assert_eq!(found.checked, [repo::rules_file(repo.path())]);
            assert_eq!(found.errors[0].message, message);
        }
    }

    #[test]
    fn good_rules_have_no_errors() {
        let found = checked(
            Some("permissions:\n    allow:\n        - run(npm test *)\n"),
            Some("deny:\n    - read(.env)\n"),
        );
        assert_eq!(found.checked.len(), 2);
        assert!(found.errors.is_empty(), "{:?}", found.errors);
    }

    #[test]
    fn a_bad_rule_shows_its_line_and_column() {
        let found = checked(
            Some("permissions:\n    allow:\n        - run(npm test *)\n        - exec(ls)\n"),
            None,
        );
        assert_eq!(found.errors.len(), 1);
        let error = &found.errors[0];
        assert_eq!((error.line, error.column), (Some(4), Some(11)));
        assert!(error.message.starts_with("exec(ls): "), "{}", error.message);
    }

    #[test]
    fn a_drop_in_a_repo_file_is_an_error() {
        let found = checked(None, Some("drop:\n    - run(gh *)\n"));
        assert_eq!(found.errors.len(), 1);
        assert!(
            found.errors[0]
                .message
                .contains("Only ~/.tako/settings.yaml")
        );
    }

    #[test]
    fn a_file_that_doesnt_parse_shows_where() {
        let found = checked(Some("permissions: [\n"), None);
        assert_eq!(found.errors.len(), 1);
        assert!(found.errors[0].line.is_some());
    }
}
