use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tako_terminal::visible;

use crate::labels::home_path;

const GIT_ENTRY: &str = ".git";
const DISKS: &str = "/Volumes";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub written: PathBuf,
    pub path: PathBuf,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooBig {
    YourHome,
    HoldsYourHome,
    WholeDisk,
}

impl TooBig {
    pub fn why(self) -> &'static str {
        match self {
            TooBig::YourHome => "Pick a smaller folder: this one is your home folder.",
            TooBig::HoldsYourHome => "Pick a smaller folder: this one holds your home folder.",
            TooBig::WholeDisk => "Pick a smaller folder: this one is a whole disk.",
        }
    }
}

pub fn written_in(setting: Option<&Value>) -> Vec<PathBuf> {
    let folders = setting.and_then(Value::as_array);
    folders
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(PathBuf::from)
        .collect()
}

pub fn read(written: Vec<PathBuf>, home: Option<&Path>) -> Vec<Linked> {
    let mut linked: Vec<Linked> = written
        .into_iter()
        .map(|written| {
            let path = real(&written);
            let name = short_name(&path, home);
            Linked {
                written,
                path,
                name,
            }
        })
        .collect();
    let mut times: HashMap<String, usize> = HashMap::new();
    for folder in &linked {
        *times.entry(folder.name.clone()).or_default() += 1;
    }
    for folder in &mut linked {
        if times[&folder.name] > 1 {
            folder.name = visible(&home_path(&folder.path, home));
        }
    }
    linked
}

pub fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn short_name(path: &Path, home: Option<&Path>) -> String {
    let repo = path.join(GIT_ENTRY).exists().then(|| path.file_name());
    match repo.flatten() {
        Some(name) => visible(&name.to_string_lossy()),
        None => visible(&home_path(path, home)),
    }
}

pub fn too_big(path: &Path, home: Option<&Path>) -> Option<TooBig> {
    let is_a_disk = path.parent().is_none_or(|above| above == Path::new(DISKS));
    if is_a_disk {
        return Some(TooBig::WholeDisk);
    }
    let home = home?;
    if path == home {
        Some(TooBig::YourHome)
    } else {
        home.starts_with(path).then_some(TooBig::HoldsYourHome)
    }
}

pub fn holds<'l>(linked: &'l [Linked], path: &Path) -> Option<&'l Linked> {
    linked
        .iter()
        .filter(|folder| path.starts_with(&folder.path))
        .max_by_key(|folder| folder.path.as_os_str().len())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_repo_shows_its_name_and_a_folder_its_path() {
        let home = tempfile::tempdir().unwrap();
        let home = real(home.path());
        for folder in [
            "repos/handbook/.git",
            "work/handbook/.git",
            "repos/api/.git",
            "specs",
        ] {
            fs::create_dir_all(home.join(folder)).unwrap();
        }
        let written = ["repos/handbook", "work/handbook", "repos/api", "specs"];
        let linked = read(
            written.map(|folder| home.join(folder)).to_vec(),
            Some(&home),
        );
        let names: Vec<&str> = linked.iter().map(|folder| folder.name.as_str()).collect();
        let expected = ["~/repos/handbook", "~/work/handbook", "api", "~/specs"];
        assert_eq!(names, expected);
    }

    #[test]
    fn a_disk_and_what_holds_your_home_are_too_big() {
        let home = Some(Path::new("/Users/example"));
        let why = |path: &str| too_big(Path::new(path), home);
        assert_eq!(why("/"), Some(TooBig::WholeDisk));
        assert_eq!(why("/Volumes/Backup"), Some(TooBig::WholeDisk));
        assert_eq!(why("/Users"), Some(TooBig::HoldsYourHome));
        assert_eq!(why("/Users/example"), Some(TooBig::YourHome));
        assert_eq!(why("/Users/example/specs"), None);
        assert_eq!(why("/Volumes/Backup/specs"), None);
    }

    #[test]
    fn only_text_in_the_list_is_a_folder() {
        let setting = json!(["/docs", 3, "/specs"]);
        let written = [PathBuf::from("/docs"), PathBuf::from("/specs")];
        assert_eq!(written_in(Some(&setting)), written);
        assert!(written_in(Some(&json!("/docs"))).is_empty());
        assert!(written_in(None).is_empty());
    }
}
