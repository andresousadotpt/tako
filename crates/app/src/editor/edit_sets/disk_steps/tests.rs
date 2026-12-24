use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

use tempfile::TempDir;

use super::*;
use crate::editor::file_store::open;

struct Repo {
    _root: TempDir,
    folder: PathBuf,
    folders: SessionFolders,
}

impl Repo {
    fn new() -> Repo {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("repo");
        fs::create_dir_all(folder.join("closed")).unwrap();
        for name in ["a", "b", "c"] {
            fs::write(folder.join(name), format!("{name}\n")).unwrap();
        }
        Repo {
            folders: SessionFolders::with(&[(&folder, true)]),
            _root: root,
            folder,
        }
    }

    fn on_disk(&self, name: &str) -> OnDisk {
        let (file, text) = open(&self.folder.join(name), &self.folders).unwrap();
        let text = Rope::from(text);
        OnDisk { file, text }
    }

    fn write(&self, name: &str) -> DiskStep {
        let old = self.on_disk(name);
        let new = OnDisk {
            file: old.file.clone(),
            text: Rope::from(format!("new {name}\n")),
        };
        DiskStep::Write {
            old: Box::new(old),
            new: Box::new(new),
        }
    }

    fn create(&self, name: &str) -> DiskStep {
        DiskStep::Create(OnDisk {
            file: DiskFile::new_at(&self.folder.join(name), &self.folders),
            text: Rope::from("new\n"),
        })
    }

    fn close_the_folder(&self) {
        let closed = self.folder.join("closed");
        fs::set_permissions(closed, PermissionsExt::from_mode(0o555)).unwrap();
    }

    fn texts(&self) -> Vec<(String, String)> {
        let mut texts: Vec<_> = fs::read_dir(&self.folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, fs::read_to_string(&path).unwrap())
            })
            .collect();
        texts.sort();
        texts
    }

    fn stops(&self, steps: Vec<DiskStep>) -> Stopped {
        let before = self.texts();
        let stopped = run_all(steps, &self.folders).unwrap_err();
        assert_eq!(self.texts(), before);
        stopped
    }

    fn stops_before_any_write(&self, steps: Vec<DiskStep>) -> Stopped {
        let inode = || fs::metadata(self.folder.join("a")).unwrap().ino();
        let before = inode();
        let stopped = self.stops(steps);
        assert_eq!(inode(), before);
        stopped
    }
}

#[test]
fn every_step_runs_and_goes_back() {
    let repo = Repo::new();
    let before = repo.texts();
    let steps = vec![
        repo.write("a"),
        repo.create("made/deep"),
        repo.create("d"),
        DiskStep::Remove(repo.on_disk("b")),
    ];
    let done = run_all(steps, &repo.folders).unwrap();
    let text = |name: &str, text: &str| (name.to_string(), text.to_string());
    let after = [text("a", "new a\n"), text("c", "c\n"), text("d", "new\n")];
    assert_eq!(repo.texts(), after);
    let deep = repo.folder.join("made/deep");
    assert_eq!(fs::read_to_string(&deep).unwrap(), "new\n");
    let back = done.into_iter().rev().map(DiskStep::back).collect();
    let undone = run_all(back, &repo.folders).unwrap();
    assert_eq!(repo.texts(), before);
    assert!(!deep.exists());
    assert_eq!(undone.len(), 4);
}

#[test]
fn a_write_that_fails_halfway_puts_the_written_files_back() {
    let repo = Repo::new();
    let steps = vec![
        repo.write("a"),
        DiskStep::Remove(repo.on_disk("b")),
        repo.create("closed/d"),
        repo.write("c"),
    ];
    repo.close_the_folder();
    let stopped = repo.stops(steps);
    assert_eq!(stopped.path, repo.folder.join("closed/d"));
    assert_eq!(stopped.error, CantSave::PermissionDenied);
    assert_eq!(stopped.still_changed, Vec::<PathBuf>::new());
}

#[test]
fn a_file_that_changed_stops_every_write() {
    let repo = Repo::new();
    let steps = vec![repo.write("a"), repo.write("b")];
    fs::write(repo.folder.join("b"), "theirs\n").unwrap();
    let stopped = repo.stops_before_any_write(steps);
    assert_eq!(stopped.path, repo.folder.join("b"));
    assert_eq!(stopped.error, CantSave::ChangedOnDisk);
}

#[test]
fn a_file_that_became_a_link_stops_every_write() {
    let repo = Repo::new();
    let outside = repo.folder.parent().unwrap().join("outside");
    fs::write(&outside, "b\n").unwrap();
    for step in [repo.write("b"), DiskStep::Remove(repo.on_disk("b"))] {
        let steps = vec![repo.write("a"), step];
        fs::remove_file(repo.folder.join("b")).unwrap();
        symlink(&outside, repo.folder.join("b")).unwrap();
        let stopped = repo.stops_before_any_write(steps);
        assert_eq!(stopped.error, CantSave::ChangedOnDisk);
        assert_eq!(fs::read_to_string(&outside).unwrap(), "b\n");
        fs::remove_file(repo.folder.join("b")).unwrap();
        fs::write(repo.folder.join("b"), "b\n").unwrap();
    }
}

#[test]
fn a_new_file_never_goes_over_a_file_or_a_link() {
    let repo = Repo::new();
    let steps = || vec![repo.write("a"), repo.create("d")];
    let (first, second) = (steps(), steps());
    fs::write(repo.folder.join("d"), "theirs\n").unwrap();
    assert_eq!(
        repo.stops_before_any_write(first).error,
        CantSave::ChangedOnDisk
    );
    fs::remove_file(repo.folder.join("d")).unwrap();
    symlink("nowhere", repo.folder.join("d")).unwrap();
    assert_eq!(
        repo.stops_before_any_write(second).error,
        CantSave::ChangedOnDisk
    );
}

#[test]
fn a_file_you_changed_since_isnt_put_back() {
    let repo = Repo::new();
    let done = run_all(vec![repo.write("a"), repo.write("b")], &repo.folders).unwrap();
    fs::write(repo.folder.join("a"), "theirs\n").unwrap();
    let still_changed = put_back(done, &repo.folders);
    assert_eq!(still_changed, [repo.folder.join("a")]);
    assert_eq!(repo.texts()[0].1, "theirs\n");
    assert_eq!(repo.texts()[1].1, "b\n");
}
