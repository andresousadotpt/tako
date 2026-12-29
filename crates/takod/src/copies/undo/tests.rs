use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::time::Duration;

use tako_protocol::types::SessionId;

use super::*;
use crate::copies::yours::Turn;
use crate::copies::{Limits, WhyLeftOut};
use crate::git::Git;
use crate::git::test_repo::git_in;
use crate::sessions::file::LastWrite;

const LONG: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
enum OnDisk {
    Folder,
    File(Vec<u8>),
    Program(Vec<u8>),
    Link(PathBuf),
}

type Files = BTreeMap<PathBuf, OnDisk>;

struct Course {
    _home: tempfile::TempDir,
    outside: tempfile::TempDir,
    _parent: tempfile::TempDir,
    folder: PathBuf,
    copies: Copies,
    base: String,
    first_arm: ArmId,
}

fn small_limits() -> Limits {
    Limits {
        files: 40,
        bytes: 10_000,
        bytes_of_a_file: 100,
        deadline: None,
    }
}

impl Course {
    fn with(prepare: impl FnOnce(&Course)) -> Course {
        let (home, parent) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folder = parent.path().canonicalize().unwrap().join("course");
        fs::create_dir(&folder).unwrap();
        let session = SessionId("course".to_string());
        let git = Git::new(&tako_testkit::git_with_no_settings());
        let copies = Copies::new(&git, home.path(), &session, &folder, "0a1b2c");
        let mut course = Course {
            _home: home,
            outside: tempfile::tempdir().unwrap(),
            _parent: parent,
            folder,
            copies: copies.with_limits(small_limits()),
            base: String::new(),
            first_arm: ArmId("writer-1".to_string()),
        };
        prepare(&course);
        let save = course.copies.save().unwrap();
        course.copies.keep_as_the_base(&save);
        course.base = save.commit;
        course
    }

    fn with_files(files: &[(&str, &str)]) -> Course {
        Course::with(|course| {
            for (path, text) in files {
                course.write(path, text);
            }
        })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn remove(&self, name: &str) {
        fs::remove_file(self.path(name)).unwrap();
    }

    fn rename(&self, from: &str, to: &str) {
        fs::rename(self.path(from), self.path(to)).unwrap();
    }

    fn link(&self, target: impl AsRef<Path>, name: &str) {
        symlink(target, self.path(name)).unwrap();
    }

    fn set_mode(&self, name: &str, mode: u32) {
        fs::set_permissions(self.path(name), Permissions::from_mode(mode)).unwrap();
    }

    fn save(&self) -> String {
        self.copies.save().unwrap().commit
    }

    fn written<'a>(&'a self, last_write: Option<&'a LastWrite>) -> Written<'a> {
        Written {
            base: &self.base,
            first_arm: &self.first_arm,
            last_write,
        }
    }

    fn arm_wrote(&self) -> LastWrite {
        let last_write = LastWrite {
            arm: self.first_arm.clone(),
            commit: self.save(),
        };
        let turn = Turn {
            before: &self.base,
            after: &last_write.commit,
        };
        self.copies.keep_yours(self.written(None), turn).unwrap();
        last_write
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn exists(&self, name: &str) -> bool {
        fs::symlink_metadata(self.path(name)).is_ok()
    }

    fn try_undo(
        &self,
        paths: Option<&[&str]>,
        last_write: Option<&LastWrite>,
        yours: Yours,
    ) -> Result<Done, CantUndo> {
        let paths: Option<Vec<String>> =
            paths.map(|paths| paths.iter().map(ToString::to_string).collect());
        let undo = Undo {
            written: self.written(last_write),
            paths: paths.as_deref(),
            yours,
            give_up_at: Instant::now() + LONG,
        };
        self.copies.undo(&undo, str::to_string)
    }

    fn undo_all(&self) -> Done {
        let last_write = self.arm_wrote();
        self.try_undo(None, Some(&last_write), Yours::Ask).unwrap()
    }

    fn undo(&self, paths: &[&str]) -> Done {
        let last_write = self.arm_wrote();
        self.try_undo(Some(paths), Some(&last_write), Yours::Ask)
            .unwrap()
    }

    fn try_redo(&self, done: &Done, after: Option<&str>) -> Result<Done, CantUndo> {
        let redo = Redo {
            base: &self.base,
            before: &done.before,
            after,
            made_folders: &done.made_folders,
            give_up_at: Instant::now() + LONG,
        };
        self.copies.redo(&redo, || ())
    }

    fn redo(&self, done: &Done) -> Done {
        self.try_redo(done, done.after.as_deref()).unwrap()
    }
}

fn files_in(folder: &Path) -> Files {
    let mut files = Files::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(inside) = folders.pop() {
        for entry in fs::read_dir(inside).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            let found = if metadata.is_symlink() {
                OnDisk::Link(fs::read_link(&path).unwrap())
            } else if metadata.is_dir() {
                folders.push(path.clone());
                OnDisk::Folder
            } else if metadata.mode() & 0o100 != 0 {
                OnDisk::Program(fs::read(&path).unwrap())
            } else {
                OnDisk::File(fs::read(&path).unwrap())
            };
            files.insert(path.strip_prefix(folder).unwrap().to_path_buf(), found);
        }
    }
    files
}

fn not_put_back(done: &Done) -> Vec<(&str, WhyNotPutBack)> {
    let not_put_back = done.not_put_back.iter();
    not_put_back
        .map(|one| (one.path.as_str(), one.why.clone()))
        .collect()
}

fn in_the_way(what: &str) -> WhyNotPutBack {
    WhyNotPutBack::InTheWay {
        what: what.to_string(),
    }
}

fn yours(result: Result<Done, CantUndo>) -> (Vec<String>, String) {
    match result {
        Err(CantUndo::YourChanges {
            files, revision, ..
        }) => (files, revision),
        other => panic!("not asked: {other:?}"),
    }
}

fn every_kind(course: &Course) {
    course.write("windows.txt", "one\r\ntwo\r\n");
    course.write("latin.txt", b"caf\xe9\n");
    course.write("utf16.txt", b"\xff\xfeh\0i\0\r\0\n\0");
    course.write("empty.txt", "");
    course.write("a\tb\nc é.txt", "odd\n");
    course.write("run.sh", "#!/bin/sh\n");
    course.set_mode("run.sh", 0o755);
    course.write("plain.sh", "#!/bin/sh\n");
    course.write("week-1/notes/deep.md", "deep\n");
    course.link("week-1/notes", "notes");
    course.link("gone", "broken");
}

#[test]
fn undo_all_brings_every_kind_of_file_back_byte_for_byte_and_redo_goes_back() {
    let course = Course::with(every_kind);
    let before = files_in(&course.folder);
    course.write("windows.txt", "one\ntwo\n");
    course.write("latin.txt", "café\n");
    course.write("utf16.txt", "hi\n");
    course.write("empty.txt", "full\n");
    course.write("a\tb\nc é.txt", "even\n");
    course.set_mode("run.sh", 0o644);
    course.set_mode("plain.sh", 0o755);
    fs::remove_dir_all(course.path("week-1")).unwrap();
    course.remove("notes");
    course.link("elsewhere", "notes");
    course.remove("broken");
    course.write("broken", "now a file\n");
    course.write("new/one/two.md", "new\n");
    let after_the_arm = files_in(&course.folder);

    let done = course.undo_all();
    assert_eq!(not_put_back(&done), []);
    assert_eq!(files_in(&course.folder), before);

    let redone = course.redo(&done);
    assert_eq!(not_put_back(&redone), []);
    assert_eq!(files_in(&course.folder), after_the_arm);
}

#[test]
fn undo_of_one_file_leaves_the_others() {
    let course = Course::with_files(&[("a.md", "a\n"), ("b.md", "b\n"), ("c.md", "c\n")]);
    course.write("a.md", "a2\n");
    course.write("b.md", "b2\n");
    course.remove("c.md");
    course.write("d.md", "d\n");
    assert_eq!(course.undo(&["a.md"]).files, ["a.md"]);
    assert_eq!(course.text("a.md"), "a\n");
    assert_eq!(course.text("b.md"), "b2\n");
    assert!(!course.exists("c.md"));
    assert!(course.exists("d.md"));
    course.undo(&["c.md"]);
    course.undo(&["d.md"]);
    assert_eq!(course.text("c.md"), "c\n");
    assert!(!course.exists("d.md"));
    assert_eq!(course.text("b.md"), "b2\n");
}

#[test]
fn a_renamed_file_gets_its_old_name_back() {
    let text = "one\ntwo\nthree\nfour\n";
    let course = Course::with_files(&[("old/name.md", text), ("same.md", "same\n")]);
    let before = files_in(&course.folder);
    fs::create_dir(course.path("new")).unwrap();
    course.rename("old/name.md", "new/name.md");
    fs::remove_dir(course.path("old")).unwrap();
    let done = course.undo(&["new/name.md"]);
    assert_eq!(done.files, ["new/name.md"]);
    assert_eq!(files_in(&course.folder), before);
    course.redo(&done);
    assert_eq!(course.text("new/name.md"), text);
    assert!(!course.exists("old"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_file_renamed_only_in_its_case_gets_its_old_name_back() {
    let course = Course::with_files(&[("notes.md", "one\ntwo\nthree\n")]);
    let before = files_in(&course.folder);
    course.rename("notes.md", "Notes.md");
    let done = course.undo_all();
    assert_eq!(not_put_back(&done), []);
    assert_eq!(files_in(&course.folder), before);
}

#[test]
fn a_file_and_a_folder_change_places() {
    let course = Course::with_files(&[("lib", "file\n"), ("app/main.py", "pass\n")]);
    let before = files_in(&course.folder);
    course.remove("lib");
    course.write("lib/a.md", "new\n");
    fs::remove_dir_all(course.path("app")).unwrap();
    course.write("app", "now a file\n");
    let after_the_arm = files_in(&course.folder);
    let done = course.undo_all();
    assert_eq!(not_put_back(&done), []);
    assert_eq!(files_in(&course.folder), before);
    course.redo(&done);
    assert_eq!(files_in(&course.folder), after_the_arm);
}

#[test]
fn a_folder_turned_into_a_link_comes_back_and_whats_behind_the_link_stays() {
    for paths in [None, Some(["lib/a.md"])] {
        let course = Course::with_files(&[("lib/a.md", "a\n")]);
        let before = files_in(&course.folder);
        let outside = course.outside.path();
        fs::write(outside.join("a.md"), "outside\n").unwrap();
        fs::write(outside.join("b.md"), "outside\n").unwrap();
        let outside_before = files_in(outside);
        fs::remove_dir_all(course.path("lib")).unwrap();
        course.link(outside, "lib");
        let done = match &paths {
            None => course.undo_all(),
            Some(paths) => course.undo(paths),
        };
        assert_eq!(not_put_back(&done), []);
        assert_eq!(files_in(&course.folder), before);
        assert_eq!(files_in(outside), outside_before);
        course.redo(&done);
        assert_eq!(fs::read_link(course.path("lib")).unwrap(), outside);
        assert_eq!(files_in(outside), outside_before);
    }
}

#[test]
fn a_link_in_the_middle_of_a_path_is_never_followed() {
    let course = Course::with_files(&[("a/b/c.md", "c\n"), ("a/b/d.md", "d\n")]);
    let outside = course.outside.path();
    fs::create_dir(outside.join("b")).unwrap();
    fs::write(outside.join("b/c.md"), "outside\n").unwrap();
    let outside_before = files_in(outside);
    fs::remove_dir_all(course.path("a")).unwrap();
    course.link(outside, "a");
    course.write(".gitignore", "/a\n");
    let last_write = course.arm_wrote();
    let done = course
        .try_undo(Some(&["a/b/c.md"]), Some(&last_write), Yours::Ask)
        .unwrap();
    assert_eq!(files_in(outside), outside_before);
    assert_eq!(not_put_back(&done), [("a/b/c.md", in_the_way("a"))]);
    assert_eq!(fs::read_link(course.path("a")).unwrap(), outside);
}

#[test]
fn a_link_that_shows_up_after_the_plan_is_not_followed() {
    let course = Course::with_files(&[("lib/a.md", "a\n")]);
    course.write("lib/a.md", "changed\n");
    course.write("lib/new.md", "new\n");
    let outside = course.outside.path();
    fs::write(outside.join("a.md"), "changed\n").unwrap();
    fs::write(outside.join("new.md"), "new\n").unwrap();
    let outside_before = files_in(outside);
    let last_write = course.arm_wrote();
    let undo = Undo {
        written: course.written(Some(&last_write)),
        paths: None,
        yours: Yours::Ask,
        give_up_at: Instant::now() + LONG,
    };
    let done = course.copies.undo(&undo, |before| {
        course.rename("lib", "moved");
        course.link(outside, "lib");
        before.to_string()
    });
    let done = done.unwrap();
    assert!(done.files.is_empty());
    assert_eq!(done.not_put_back.len(), 2);
    assert_eq!(files_in(outside), outside_before);
    assert_eq!(course.text("moved/a.md"), "changed\n");
    assert_eq!(course.text("moved/new.md"), "new\n");
}

#[test]
fn a_file_that_changes_after_the_plan_stays() {
    let course = Course::with_files(&[("a.md", "a\n"), ("gone.md", "gone\n")]);
    course.write("a.md", "arm\n");
    course.write("new.md", "arm\n");
    course.remove("gone.md");
    let last_write = course.arm_wrote();
    let undo = Undo {
        written: course.written(Some(&last_write)),
        paths: None,
        yours: Yours::Ask,
        give_up_at: Instant::now() + LONG,
    };
    let done = course.copies.undo(&undo, |before| {
        course.write("a.md", "you\n");
        course.write("new.md", "you\n");
        course.write("gone.md", "you\n");
        before.to_string()
    });
    let done = done.unwrap();
    assert!(done.files.is_empty());
    for name in ["a.md", "new.md", "gone.md"] {
        assert_eq!(course.text(name), "you\n", "{name}");
    }
    let changed_again = WhyNotPutBack::ChangedAgain;
    let mut why = not_put_back(&done);
    why.sort_by_key(|(path, _)| *path);
    assert_eq!(
        why,
        [
            ("a.md", changed_again.clone()),
            ("gone.md", in_the_way("gone.md")),
            ("new.md", changed_again),
        ]
    );
    assert!(
        !files_in(&course.folder)
            .keys()
            .any(|path| { path.to_string_lossy().contains(".tako-undo") })
    );
}

#[test]
fn what_tako_doesnt_copy_is_never_touched() {
    let large = "x".repeat(200);
    let course = Course::with(|course| {
        course.write("notes.md", "one\n");
        course.write(".gitignore", "private/\n");
    });
    course.write(".env", "TOKEN=1\n");
    course.write("data/large.csv", &large);
    course.write("closed.txt", "closed\n");
    course.set_mode("closed.txt", 0o000);
    course.write("private/diary.md", "mine\n");
    course.write("node_modules/a/index.js", "a\n");
    fs::create_dir(course.path("tool")).unwrap();
    git_in(&course.path("tool"), &["init", "--quiet"]);
    course.write("tool/main.rs", "fn main() {}\n");
    course.write("notes.md", "two\n");
    let done = course.undo_all();
    assert_eq!(done.files, ["notes.md"]);
    assert_eq!(course.text("notes.md"), "one\n");
    course.set_mode("closed.txt", 0o600);
    assert_eq!(course.text(".env"), "TOKEN=1\n");
    assert_eq!(course.text("data/large.csv"), large);
    assert_eq!(course.text("closed.txt"), "closed\n");
    assert_eq!(course.text("private/diary.md"), "mine\n");
    assert_eq!(course.text("node_modules/a/index.js"), "a\n");
    assert_eq!(course.text("tool/main.rs"), "fn main() {}\n");
    assert!(course.exists("tool/.git/HEAD"));
}

#[test]
fn a_file_that_tako_starts_to_copy_later_is_not_a_new_file() {
    let large = "x".repeat(200);
    let course = Course::with(|course| {
        course.write(".gitignore", "private/\nlog.txt\n");
        course.write("private/diary.md", "mine\n");
        course.write("log.txt", "mine\n");
        course.write("data.csv", &large);
        course.write(".env", "TOKEN=1\n");
        course.write("node_modules/mine.js", "mine\n");
    });
    course.write(".gitignore", "");
    course.write("data.csv", "small\n");
    course.rename(".env", "settings.txt");
    course.rename("node_modules/mine.js", "mine.js");
    let done = course.undo_all();
    assert_eq!(done.files, [".gitignore"]);
    let mut left = not_put_back(&done);
    left.sort_by_key(|(path, _)| *path);
    let expected = [
        "data.csv",
        "log.txt",
        "mine.js",
        "private/diary.md",
        "settings.txt",
    ];
    assert_eq!(left, expected.map(|path| (path, WhyNotPutBack::NoCopy)));
    assert_eq!(course.text("settings.txt"), "TOKEN=1\n");
    assert_eq!(course.text("private/diary.md"), "mine\n");
    assert_eq!(course.text("mine.js"), "mine\n");
    assert_eq!(course.text("data.csv"), "small\n");
}

#[test]
fn a_file_with_no_copy_at_the_base_stays_when_the_arm_wrote_it_again() {
    let course = Course::with(|course| {
        course.write(".gitignore", "settings.toml\n");
        course.write("settings.toml", "mine\n");
        course.write("data.csv", "small\n");
        course.save();
        course.write("data.csv", "x".repeat(200));
    });
    assert_eq!(course.copies.save().unwrap().left_out.len(), 1);
    course.write(".gitignore", "");
    for name in ["settings.toml", "data.csv"] {
        course.write("aside", "arm\n");
        course.rename("aside", name);
    }
    let done = course.undo_all();
    assert_eq!(done.files, [".gitignore"]);
    let mut left = not_put_back(&done);
    left.sort_by_key(|(path, _)| *path);
    let expected = ["data.csv", "settings.toml"];
    assert_eq!(left, expected.map(|path| (path, WhyNotPutBack::NoCopy)));
    assert_eq!(course.text("settings.toml"), "arm\n");
    assert_eq!(course.text("data.csv"), "arm\n");
}

#[test]
fn a_file_with_no_copy_that_replaced_another_one_stays() {
    let course = Course::with_files(&[("notes.md", "one\n"), (".env", "TOKEN=1\n")]);
    course.rename(".env", "notes.md");
    let done = course.undo_all();
    assert_eq!(not_put_back(&done), [("notes.md", WhyNotPutBack::NoCopy)]);
    assert_eq!(course.text("notes.md"), "TOKEN=1\n");
}

#[test]
fn an_uncopied_file_stays_where_undo_wants_to_write() {
    let large = "x".repeat(200);
    let course = Course::with_files(&[("a.md", "a\n"), ("out/b.md", "b\n"), ("c/d.md", "d\n")]);
    course.write("a.md", &large);
    fs::remove_dir_all(course.path("out")).unwrap();
    course.write("out", "ignored\n");
    course.write(".gitignore", "/out\n");
    git_in(&course.path("c"), &["init", "--quiet"]);
    course.write("c/d.md", "changed\n");
    let done = course.undo_all();
    let mut left = not_put_back(&done);
    left.sort_by_key(|(path, _)| *path);
    assert_eq!(
        left,
        [
            ("a.md", WhyNotPutBack::NoCopy),
            ("c/d.md", WhyNotPutBack::NoCopy),
            ("out/b.md", in_the_way("out")),
        ]
    );
    assert_eq!(course.text("a.md"), large);
    assert_eq!(course.text("out"), "ignored\n");
    assert_eq!(course.text("c/d.md"), "changed\n");
}

#[test]
fn your_own_change_asks_first() {
    let course = Course::with_files(&[("a.md", "a\n"), ("b.md", "b\n"), ("c.md", "c\n")]);
    course.write("a.md", "arm\n");
    course.write("b.md", "arm\n");
    let last_write = course.arm_wrote();
    course.write("a.md", "you\n");
    course.write("c.md", "you\n");
    course.write("d.md", "you\n");

    let undone = course.try_undo(Some(&["b.md"]), Some(&last_write), Yours::Ask);
    assert_eq!(undone.unwrap().files, ["b.md"]);

    let ask = course.try_undo(None, Some(&last_write), Yours::Ask);
    let (files, revision) = yours(ask);
    assert_eq!(files, ["a.md", "c.md", "d.md"]);
    assert_eq!(course.text("a.md"), "you\n");

    course.write("c.md", "you again\n");
    let lose = Yours::Lose(revision.clone());
    let (files, second) = yours(course.try_undo(None, Some(&last_write), lose));
    assert_eq!(files, ["a.md", "c.md", "d.md"]);
    assert_ne!(revision, second);
    assert_eq!(course.text("c.md"), "you again\n");

    let done = course.try_undo(None, Some(&last_write), Yours::Lose(second));
    assert_eq!(done.unwrap().files, ["a.md", "c.md", "d.md"]);
    assert_eq!(course.text("a.md"), "a\n");
    assert_eq!(course.text("c.md"), "c\n");
    assert!(!course.exists("d.md"));
}

#[test]
fn keep_them_takes_back_only_the_arms_changes() {
    let course = Course::with_files(&[("a.md", "a\n"), ("b.md", "b\n")]);
    course.write("a.md", "arm\n");
    course.write("b.md", "arm\n");
    let last_write = course.arm_wrote();
    course.write("a.md", "you\n");
    let done = course.try_undo(None, Some(&last_write), Yours::Keep);
    assert_eq!(done.unwrap().files, ["b.md"]);
    assert_eq!(course.text("a.md"), "you\n");
    assert_eq!(course.text("b.md"), "b\n");
}

#[test]
fn with_no_save_after_a_turn_every_change_can_be_yours() {
    let course = Course::with_files(&[("a.md", "a\n")]);
    course.write("a.md", "who wrote this\n");
    for unknown in [None, Some("nonsense"), Some("--help")] {
        let unknown = unknown.map(|commit| LastWrite {
            arm: ArmId("writer-2".to_string()),
            commit: commit.to_string(),
        });
        let unknown = unknown.as_ref();
        let (files, _) = yours(course.try_undo(None, unknown, Yours::Ask));
        assert_eq!(files, ["a.md"]);
        let lose = Yours::Lose("--help".to_string());
        yours(course.try_undo(None, unknown, lose));
    }
}

#[test]
fn your_new_file_that_an_arm_renamed_still_asks() {
    let course = Course::with_files(&[("a.md", "a\n")]);
    let first = course.arm_wrote();
    course.write("yours.md", "a file you made between two turns\n");
    let before = course.save();
    course.rename("yours.md", "named-by-the-arm.md");
    let last_write = LastWrite {
        arm: ArmId("writer-2".to_string()),
        commit: course.save(),
    };
    let turn = Turn {
        before: &before,
        after: &last_write.commit,
    };
    let written = course.written(Some(&first));
    course.copies.keep_yours(written, turn).unwrap();
    match course.try_undo(None, Some(&last_write), Yours::Ask) {
        Err(CantUndo::YourChanges { files, after, .. }) => {
            assert_eq!(files, ["named-by-the-arm.md"]);
            assert_eq!(after, Some(first.arm));
        }
        other => panic!("not asked: {other:?}"),
    }
}

#[test]
fn an_empty_folder_goes_away_only_when_its_new() {
    let course = Course::with(|course| {
        course.write("a.md", "a\n");
        fs::create_dir(course.path("was-empty")).unwrap();
        course.write("only-secret/.env", "TOKEN=1\n");
    });
    course.write("was-empty/new.md", "new\n");
    course.write("only-secret/new.md", "new\n");
    course.write("new/deep/new.md", "new\n");
    course.write("with-a-secret/new.md", "new\n");
    course.write("with-a-secret/.env", "TOKEN=2\n");
    let done = course.undo_all();
    assert_eq!(not_put_back(&done), []);
    let left: Vec<_> = files_in(&course.folder).into_keys().collect();
    let expected = [
        "a.md",
        "only-secret",
        "only-secret/.env",
        "was-empty",
        "with-a-secret",
        "with-a-secret/.env",
    ];
    assert_eq!(left, expected.map(PathBuf::from));
}

#[test]
fn an_undo_that_fails_halfway_says_so_and_goes_on_from_there() {
    let course = Course::with_files(&[("a.md", "a\n"), ("closed/b.md", "b\n")]);
    let before = files_in(&course.folder);
    course.write("a.md", "arm\n");
    course.write("closed/b.md", "arm\n");
    course.write("closed/new.md", "arm\n");
    let after_the_arm = files_in(&course.folder);
    course.set_mode("closed", 0o500);
    let done = course.undo_all();
    assert_eq!(done.files, ["a.md"]);
    let failed = WhyNotPutBack::Failed {
        message: "Permission denied".to_string(),
    };
    assert_eq!(
        not_put_back(&done),
        [("closed/b.md", failed.clone()), ("closed/new.md", failed)]
    );
    assert_eq!(course.text("closed/b.md"), "arm\n");
    course.set_mode("closed", 0o700);
    let redone = course.redo(&done);
    assert_eq!(not_put_back(&redone), []);
    assert_eq!(files_in(&course.folder), after_the_arm);

    course.set_mode("closed", 0o500);
    course.undo_all();
    course.set_mode("closed", 0o700);
    let second = course.undo_all();
    assert_eq!(not_put_back(&second), []);
    assert_eq!(files_in(&course.folder), before);
}

#[test]
fn redo_never_overwrites_a_change_made_after_the_undo() {
    let course = Course::with_files(&[("a.md", "a\n"), ("b.md", "b\n")]);
    course.write("a.md", "arm\n");
    let done = course.undo_all();
    course.write("b.md", "you\n");
    let (files, _) = yours(course.try_redo(&done, done.after.as_deref()));
    assert_eq!(files, ["b.md"]);
    assert_eq!(course.text("a.md"), "a\n");
    course.write("b.md", "b\n");
    course.write("a.md", "you\n");
    yours(course.try_redo(&done, done.after.as_deref()));
    assert_eq!(course.text("a.md"), "you\n");
}

#[test]
fn redo_works_after_an_undo_that_stopped_halfway_and_keeps_later_changes() {
    let course = Course::with_files(&[("a.md", "a\n"), ("b.md", "b\n")]);
    course.write("a.md", "arm\n");
    course.write("b.md", "arm\n");
    let stopped = Done {
        before: course.save(),
        ..Done::default()
    };
    course.write("a.md", "a\n");
    course.write("b.md", "you\n");
    let (files, _) = yours(course.try_redo(&stopped, None));
    assert_eq!(files, ["b.md"]);
    course.write("b.md", "arm\n");
    course.try_redo(&stopped, None).unwrap();
    assert_eq!(course.text("a.md"), "arm\n");
    assert_eq!(course.text("b.md"), "arm\n");
}

#[test]
fn with_no_save_nothing_is_undone() {
    let course = Course::with_files(&[("a.md", "a\n")]);
    course.write("a.md", "arm\n");
    let last_write = course.arm_wrote();
    for name in 0..50 {
        course.write(&format!("many/{name}.md"), "x");
    }
    let before = files_in(&course.folder);
    let undone = course.try_undo(None, Some(&last_write), Yours::Ask);
    assert!(matches!(
        undone,
        Err(CantUndo::CantSave(CantSave::HoldsTooMuch))
    ));
    assert_eq!(files_in(&course.folder), before);
}

#[test]
fn with_no_base_or_no_time_left_nothing_is_undone() {
    let course = Course::with_files(&[("a.md", "a\n")]);
    course.write("a.md", "arm\n");
    let last_write = course.arm_wrote();
    let undo = Undo {
        written: course.written(Some(&last_write)),
        paths: None,
        yours: Yours::Ask,
        give_up_at: Instant::now(),
    };
    let late = course.copies.undo(&undo, |_| panic!("it started"));
    assert!(matches!(late, Err(CantUndo::TooSlow)));
    course.copies.store.remove().unwrap();
    let lost = course.try_undo(None, Some(&last_write), Yours::Ask);
    assert!(matches!(lost, Err(CantUndo::NothingToGoBackTo(_))));
    assert_eq!(course.text("a.md"), "arm\n");
}

#[test]
fn no_filter_hook_or_attribute_of_the_folder_runs() {
    let course = Course::with(|course| {
        git_in(&course.folder, &["init", "--quiet"]);
        let ran = course.outside.path().join("ran");
        let runs = format!("touch '{}'; cat", ran.display());
        for (name, value) in [
            ("filter.x.clean", runs.as_str()),
            ("filter.x.smudge", runs.as_str()),
            ("core.autocrlf", "true"),
        ] {
            git_in(&course.folder, &["config", name, value]);
        }
        course.write(".gitattributes", "* text=auto eol=crlf ident filter=x\n");
        course.write("a.txt", "$Id$\none\n");
    });
    let before = files_in(&course.folder);
    course.write("a.txt", "arm\n");
    course.write(".gitattributes", "* text eol=lf filter=x\n");
    let done = course.undo_all();
    assert_eq!(not_put_back(&done), []);
    assert_eq!(files_in(&course.folder), before);
    course.redo(&done);
    assert_eq!(course.text("a.txt"), "arm\n");
    assert!(!course.outside.path().join("ran").exists());
}

#[test]
fn a_file_keeps_its_permissions() {
    let course = Course::with_files(&[("a.md", "a\n")]);
    course.set_mode("a.md", 0o640);
    course.write("a.md", "arm\n");
    course.undo_all();
    let mode = fs::metadata(course.path("a.md")).unwrap().mode();
    assert_eq!(mode & 0o777, 0o640);
}

#[test]
fn a_private_file_comes_back_private() {
    let mode_of = |course: &Course, name: &str| {
        let metadata = fs::metadata(course.path(name)).unwrap();
        metadata.mode() & 0o777
    };
    let course = Course::with(|course| {
        for name in ["gone.md", "moved.md", "opened.md", "diary/today.md"] {
            course.write(name, format!("{name}, a private file with some text\n"));
            course.set_mode(name, 0o600);
        }
        course.write("run.sh", "true\n");
        course.set_mode("run.sh", 0o700);
        course.set_mode("diary", 0o700);
        course.write("open.md", "open\n");
    });
    for name in [
        "gone.md",
        "opened.md",
        "run.sh",
        "open.md",
        "diary/today.md",
    ] {
        course.remove(name);
    }
    fs::remove_dir(course.path("diary")).unwrap();
    course.write("opened.md", "arm\n");
    course.set_mode("opened.md", 0o644);
    course.write("arms.md", "arm\n");
    course.set_mode("arms.md", 0o600);
    course.rename("moved.md", "new-name.md");
    let open = mode_of(&course, "opened.md");
    let done = course.undo_all();
    assert_eq!(not_put_back(&done), []);
    for name in ["gone.md", "moved.md", "opened.md", "diary/today.md"] {
        assert_eq!(mode_of(&course, name), 0o600, "{name}");
    }
    assert_eq!(mode_of(&course, "run.sh"), 0o700);
    assert_eq!(mode_of(&course, "diary"), 0o700);
    assert_eq!(mode_of(&course, "open.md"), open);

    course.redo(&done);
    for name in ["arms.md", "new-name.md"] {
        assert_eq!(mode_of(&course, name), 0o600, "{name}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_file_you_locked_stays() {
    let course = Course::with_files(&[("a.md", "a\n")]);
    course.write("a.md", "arm\n");
    let set_lock = |flag: &str| {
        let mut change = std::process::Command::new("/usr/bin/chflags");
        let path = course.path("a.md");
        assert!(change.arg(flag).arg(path).status().unwrap().success());
    };
    set_lock("uchg");
    let done = course.undo_all();
    let left = files_in(&course.folder);
    set_lock("nouchg");
    let failed = WhyNotPutBack::Failed {
        message: "Operation not permitted".to_string(),
    };
    assert_eq!(not_put_back(&done), [("a.md", failed)]);
    let expected = (PathBuf::from("a.md"), OnDisk::File(b"arm\n".to_vec()));
    assert_eq!(left, Files::from([expected]));
}

#[test]
fn a_file_that_grew_too_large_is_named_and_stays() {
    let course = Course::with_files(&[("grows.csv", "small\n"), ("a.md", "a\n")]);
    course.write("grows.csv", "x".repeat(200));
    course.write("a.md", "arm\n");
    let save = course.copies.save().unwrap();
    assert_eq!(save.left_out[0].why, WhyLeftOut::TooLarge { bytes: 200 });
    let done = course.undo_all();
    assert_eq!(done.files, ["a.md"]);
    assert_eq!(not_put_back(&done), [("grows.csv", WhyNotPutBack::NoCopy)]);
}

mod race {
    use std::ffi::OsStr;

    use tako_platform::files::Folder;

    use super::super::disk::{Copied, Place};
    use super::*;
    use crate::copies::tree::{Entry, Kind};

    fn entry(text: &str) -> Entry {
        Entry {
            kind: Kind::File,
            id: String::new(),
            size: text.len() as u64,
        }
    }

    #[test]
    fn a_file_that_changes_right_before_the_swap_comes_back() {
        let course = Course::with_files(&[("a.md", "arm\n")]);
        let known = FolderAtSave::read(&course.copies.store.at_the_base(), &course.base);
        let (now, wanted) = (entry("arm\n"), entry("base\n"));
        let now = Copied {
            entry: &now,
            bytes: b"arm\n",
        };
        let wanted = Copied {
            entry: &wanted,
            bytes: b"base\n",
        };
        let place = Place {
            folder: Folder::open(&course.folder).unwrap(),
            path: Path::new("a.md"),
            name: OsStr::new("a.md"),
        };
        let current = place.check(place.name, &now, known.as_ref()).ok().unwrap();
        let aside = place
            .write_aside(&wanted, current.as_ref(), None)
            .ok()
            .unwrap();
        course.write("a.md", "you\n");
        let swapped = place.swap_with(&aside, &now, &wanted, known.as_ref());
        assert_eq!(swapped.err().unwrap().0, WhyNotPutBack::ChangedAgain);
        assert_eq!(course.text("a.md"), "you\n");
        assert_eq!(files_in(&course.folder).len(), 1);
    }
}
