use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use tako_protocol::storage::FileError;

use super::name;
use crate::yaml::{MAX_YAML_BYTES, file_error};

const README: &str = "README.md";

pub struct Kind<T> {
    pub folder: &'static str,
    pub extensions: &'static [&'static str],
    pub parse: fn(&Path, &str) -> Result<T, FileError>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DefinitionFile<T> {
    pub name: String,
    pub path: PathBuf,
    pub read: Result<T, FileError>,
}

pub fn read<T>(
    folder: &Path,
    kind: &Kind<T>,
    why_ignored: impl Fn(&Path) -> Option<String>,
) -> Vec<DefinitionFile<T>> {
    let mut files: Vec<DefinitionFile<T>> = paths(folder, kind.extensions)
        .into_iter()
        .map(|path| DefinitionFile {
            name: name::of_file(&path),
            read: match why_ignored(&path) {
                Some(why) => Err(file_error(&path, why)),
                None => read_file(&path, kind),
            },
            path,
        })
        .collect();
    refuse_files_with_the_same_name(&mut files);
    files
}

fn paths(folder: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_definition(path, extensions))
        .collect();
    paths.sort();
    paths
}

fn is_definition(path: &Path, extensions: &[&str]) -> bool {
    let file_name = path.file_name().and_then(|name| name.to_str());
    let extension = path.extension().and_then(|extension| extension.to_str());
    file_name.is_some_and(|name| !name.starts_with('.') && name != README)
        && extension.is_some_and(|extension| extensions.contains(&extension))
        && path.is_file()
}

fn read_file<T>(path: &Path, kind: &Kind<T>) -> Result<T, FileError> {
    let cant_read = |error| file_error(path, format!("Can't read the file: {error}."));
    let length = fs::metadata(path).map_err(cant_read)?.len();
    if length > MAX_YAML_BYTES as u64 {
        return Err(file_error(
            path,
            format!("The file is over {MAX_YAML_BYTES} bytes."),
        ));
    }
    let text = fs::read_to_string(path).map_err(cant_read)?;
    (kind.parse)(path, &text)
}

fn refuse_files_with_the_same_name<T>(files: &mut [DefinitionFile<T>]) {
    let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in files.iter() {
        names
            .entry(file.name.clone())
            .or_default()
            .push(file_name(&file.path));
    }
    for file in files {
        let same = &names[&file.name];
        if same.len() > 1 {
            let message = format!(
                "{} have the same name, so tako uses none of them. Keep one.",
                same.join(" and ")
            );
            file.read = Err(file_error(&file.path, message));
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIND: Kind<String> = Kind {
        folder: "arms",
        extensions: &["yaml", "md"],
        parse: |_, text| Ok(text.to_string()),
    };

    fn read_folder(files: &[(&str, &str)]) -> Vec<DefinitionFile<String>> {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            fs::write(folder.path().join(name), text).unwrap();
        }
        read(folder.path(), &KIND, |_| None)
    }

    #[test]
    fn reads_only_the_files_of_its_kind() {
        let files = read_folder(&[
            ("writer.yaml", "w"),
            ("reader.md", "r"),
            ("README.md", ""),
            (".hidden.md", ""),
            ("notes.txt", ""),
        ]);
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["reader", "writer"]);
        assert_eq!(files[0].read, Ok("r".to_string()));
    }

    #[test]
    fn a_folder_that_isnt_there_has_no_files() {
        assert_eq!(read(Path::new("/nowhere"), &KIND, |_| None), []);
    }

    #[test]
    fn refuses_two_files_with_the_same_name() {
        let files = read_folder(&[("reader.md", "r"), ("reader.yaml", "r")]);
        for file in files {
            let error = file.read.unwrap_err();
            assert_eq!(
                error.message,
                "reader.md and reader.yaml have the same name, so tako uses none of them. Keep one."
            );
        }
    }

    #[test]
    fn refuses_a_file_that_is_too_big() {
        let big = "a".repeat(MAX_YAML_BYTES + 1);
        let files = read_folder(&[("reader.md", &big)]);
        assert!(files[0].read.is_err());
    }
}
