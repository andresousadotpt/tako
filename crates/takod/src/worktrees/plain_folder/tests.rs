use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::process::Command;

use tako_protocol::types::SessionId;
use tako_protocol::worktree::{FileStatus, WhyLeftOut};

use super::*;
use crate::copies::Limits;
use crate::git::test_repo::{self, git_in};
use crate::worktrees::file_diff::{self, NewSide};

struct Course {
    _home: tempfile::TempDir,
    folder: tempfile::TempDir,
    copies: Copies,
}

impl Course {
    fn with(files: &[(&str, &str)]) -> (Course, String) {
        Course::with_git(&tako_testkit::git_with_no_settings(), files)
    }

    fn with_git(git: &Path, files: &[(&str, &str)]) -> (Course, String) {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let session = SessionId("course".to_string());
        let copies = Copies::new(
            &test_repo::git_of(git),
            home.path(),
            &session,
            folder.path(),
            "0a1b",
        );
        let course = Course {
            _home: home,
            folder,
            copies,
        };
        for (path, text) in files {
            course.write(path, text);
        }
        let base = course.copies.save().unwrap().commit;
        (course, base)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn remove(&self, name: &str) {
        fs::remove_file(self.path(name)).unwrap();
    }

    fn read(&self, base: &str, scope: Scope, before: Option<&Reading>) -> Reading {
        let folder = self.folder.path();
        let read = read(&self.copies, folder, base, scope, before);
        read.unwrap().reading
    }

    fn read_everything(&self, base: &str) -> Reading {
        self.read(base, Scope::Everything, None)
    }

    fn every_file(&self) -> BTreeMap<PathBuf, (Vec<u8>, i64, i64, u32)> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.folder.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let entry = entry.unwrap();
                let (path, metadata) = (entry.path(), entry.metadata().unwrap());
                let bytes = match metadata.is_dir() {
                    true => Vec::new(),
                    false => fs::read(&path).unwrap(),
                };
                let times = (metadata.mtime(), metadata.mtime_nsec());
                files.insert(path.clone(), (bytes, times.0, times.1, metadata.mode()));
                if metadata.is_dir() {
                    folders.push(path);
                }
            }
        }
        files
    }
}

fn only(paths: &[&str]) -> Scope {
    Scope::only(paths.iter().map(PathBuf::from))
}

fn shown(reading: &Reading) -> Vec<(&str, FileStatus, u32, u32)> {
    let files = reading.files.values().map(|file| &file.change);
    files
        .map(|change| {
            let path = change.path.as_str();
            (path, change.status, change.added, change.removed)
        })
        .collect()
}

fn left_out(reading: &Reading) -> Vec<(&str, WhyLeftOut)> {
    let left_out = reading.left_out.iter();
    left_out
        .map(|one| (one.path.to_str().unwrap(), one.why))
        .collect()
}

#[test]
fn holds_each_change_since_the_base_also_after_more_saves() {
    let (course, base) = Course::with(&[("graph.py", "one\ntwo\n"), ("old.md", "gone\n")]);
    course.write("graph.py", "one\n2\n3\n");
    course.write("tests/new.py", "pass\n");
    course.remove("old.md");
    let expected = [
        ("graph.py", FileStatus::Modified, 2, 1),
        ("old.md", FileStatus::Deleted, 0, 1),
        ("tests/new.py", FileStatus::Added, 1, 0),
    ];
    let reading = course.read_everything(&base);
    assert_eq!(shown(&reading), expected);
    let changes = reading.files.values().map(|file| &file.change);
    assert!(
        changes
            .into_iter()
            .all(|change| reading.is_uncommitted(change))
    );

    course.copies.save().unwrap();
    assert_eq!(shown(&course.read_everything(&base)), expected);
    let next = course.copies.save().unwrap().commit;
    assert!(course.read_everything(&next).files.is_empty());
}

#[test]
fn a_renamed_file_is_one_change() {
    let text: String = (0..9).map(|n| format!("line {n}\n")).collect();
    let (course, base) = Course::with(&[("notes.md", &text)]);
    fs::create_dir(course.path("week-1")).unwrap();
    fs::rename(course.path("notes.md"), course.path("week-1/notes.md")).unwrap();
    let reading = course.read(&base, only(&["notes.md", "week-1"]), None);
    assert_eq!(
        shown(&reading),
        [("week-1/notes.md", FileStatus::Renamed, 0, 0)]
    );
    let change = &reading.files["week-1/notes.md"].change;
    assert_eq!(change.old_path.as_deref(), Some("notes.md"));
}

#[test]
fn a_new_case_in_a_name_is_no_new_file() {
    let (course, base) = Course::with(&[("notes.md", "one\n")]);
    fs::rename(course.path("notes.md"), course.path("Notes.md")).unwrap();
    let reading = course.read_everything(&base);
    assert_eq!(shown(&reading), [("Notes.md", FileStatus::Renamed, 0, 0)]);
}

#[test]
fn names_what_tako_doesnt_copy_and_shows_no_change_in_it() {
    let (course, base) = Course::with(&[("notes.md", "one\n"), ("week-1/a.md", "a\n")]);
    course.write("notes.md", "a".repeat(11 * 1024 * 1024));
    course.write(".env", "PLACEHOLDER=1\n");
    course.write("week-1/a.md", "b\n");
    git_in(&course.path("week-1"), &["init", "-q"]);
    let reading = course.read_everything(&base);
    assert!(reading.files.is_empty(), "{:?}", shown(&reading));
    assert_eq!(
        left_out(&reading),
        [
            (".env", WhyLeftOut::OftenHoldsSecrets),
            ("notes.md", WhyLeftOut::TooLarge { bytes: 11_534_336 }),
            ("week-1", WhyLeftOut::RepoOfItsOwn),
        ]
    );
}

#[test]
fn a_change_in_one_file_reads_only_that_file() {
    let (course, base) = Course::with(&[("a.md", "a\n"), ("b.md", "b\n")]);
    let first = course.read_everything(&base);
    course.write("a.md", "one\n");
    course.write("b.md", "two\n");
    let second = course.read(&base, only(&["a.md"]), Some(&first));
    assert_eq!(shown(&second), [("a.md", FileStatus::Modified, 1, 1)]);
    let third = course.read(&base, only(&["b.md"]), Some(&second));
    assert_eq!(third, course.read_everything(&base));
}

type Step<'a> = (&'a [&'a str], &'a dyn Fn(&Course));

#[test]
fn each_small_read_finds_what_a_full_one_does() {
    let text: String = (0..9).map(|n| format!("line {n}\n")).collect();
    let (course, base) = Course::with(&[
        ("a.md", "a\n"),
        ("week-1/b.md", &text),
        ("week-1/c.md", "c\n"),
        ("data.csv", "1\n"),
        (".gitignore", "out/\n"),
    ]);
    let steps: Vec<Step> = vec![
        (&["a.md"], &|course| course.write("a.md", "b\n")),
        (&["new/x/y.md", "new"], &|course| {
            course.write("new/x/y.md", "y\n")
        }),
        (&["week-1/b.md", "new/b.md"], &|course| {
            fs::rename(course.path("week-1/b.md"), course.path("new/b.md")).unwrap();
        }),
        (&["new/b.md"], &|course| {
            course.write("new/b.md", "all new\n")
        }),
        (&["a.md"], &|course| course.write("a.md", "a\n")),
        (&[".env", "new/x/.env"], &|course| {
            course.write(".env", "PLACEHOLDER=1\n");
            course.write("new/x/.env", "PLACEHOLDER=1\n");
        }),
        (&["new"], &|course| {
            git_in(&course.path("new"), &["init", "-q"]);
        }),
        (&["new"], &|course| {
            fs::remove_dir_all(course.path("new/.git")).unwrap()
        }),
        (&["out/a.log"], &|course| course.write("out/a.log", "log\n")),
        (&[".env"], &|course| course.remove(".env")),
        (&["data.csv"], &|course| {
            course.remove("data.csv");
            course.write("data.csv/part.csv", "1\n");
        }),
        (&["data.csv"], &|course| {
            fs::remove_dir_all(course.path("data.csv")).unwrap();
            course.write("data.csv", "2\n");
        }),
        (&["week-1", "week-2"], &|course| {
            fs::rename(course.path("week-1"), course.path("week-2")).unwrap();
            symlink("week-2", course.path("week-1")).unwrap();
        }),
        (&["a.md"], &|course| {
            let run = Permissions::from_mode(0o755);
            fs::set_permissions(course.path("a.md"), run).unwrap();
        }),
    ];
    let mut before = course.read_everything(&base);
    for (number, (paths, change)) in steps.into_iter().enumerate() {
        change(&course);
        let after = course.read(&base, only(paths), Some(&before));
        assert_eq!(after, course.read_everything(&base), "{paths:?}");
        before = after;
        if number % 3 == 2 {
            course.copies.save().unwrap();
        }
    }
}

#[test]
fn more_new_files_than_tako_reads_still_show() {
    let (course, base) = Course::with(&[]);
    for number in 0..5_002 {
        fs::write(course.path(&format!("{number:04}.md")), "one\n").unwrap();
    }
    let reading = course.read_everything(&base);
    assert_eq!(reading.files.len(), 5_002);
    assert_eq!(reading.files["0000.md"].change.added, 1);
    assert_eq!(reading.files["5001.md"].change.added, 0);
}

#[test]
fn a_folder_over_the_limit_says_so() {
    let (course, base) = Course::with(&[("a.md", "a\n")]);
    let limits = Limits {
        files: 1,
        ..Limits::default()
    };
    let copies = Course {
        copies: course.copies.with_limits(limits),
        ..course
    };
    copies.write("b.md", "b\n");
    let folder = copies.folder.path();
    let failed = read(&copies.copies, folder, &base, Scope::Everything, None);
    let error = failed.err().unwrap().to_string();
    assert_eq!(error, "The folder holds too much to compare.");
}

#[test]
fn nothing_from_the_folder_runs_and_no_byte_in_it_changes() {
    let proof = tempfile::tempdir().unwrap();
    let ran = proof.path().join("ran");
    let run = format!("touch '{}'; cat", ran.display());
    let settings = proof.path().join("settings");
    let yours = [
        ("filter.yours.clean", run.as_str()),
        ("filter.yours.smudge", &run),
        ("filter.yours.process", &run),
        ("diff.yours.textconv", &run),
        ("diff.yours.command", &run),
        ("diff.external", &run),
        ("core.fsmonitor", &run),
        ("core.hooksPath", "hooks"),
    ];
    for (name, value) in yours {
        let set = ["config", "--file", settings.to_str().unwrap(), name, value];
        assert!(Command::new("git").args(set).status().unwrap().success());
    }
    let git = proof.path().join("git");
    let script = format!(
        "#!/bin/sh\nexport GIT_CONFIG_GLOBAL=\"${{GIT_CONFIG_GLOBAL-{}}}\"\nexec git \"$@\"\n",
        settings.display()
    );
    fs::write(&git, script).unwrap();
    fs::set_permissions(&git, Permissions::from_mode(0o755)).unwrap();

    let attributes = "*.txt filter=yours diff=yours text eol=crlf\n";
    let (course, base) = Course::with_git(&git, &[(".gitattributes", attributes)]);
    git_in(course.folder.path(), &["init", "-q"]);
    fs::copy(&settings, course.path(".git/config")).unwrap();
    for hook in ["post-index-change", "pre-commit", "fsmonitor-watchman"] {
        course.write(&format!(".git/hooks/{hook}"), format!("#!/bin/sh\n{run}\n"));
        let run = Permissions::from_mode(0o755);
        fs::set_permissions(course.path(&format!(".git/hooks/{hook}")), run).unwrap();
    }
    course.write("windows.txt", "one\r\ntwo\r\n");
    course.write("latin.txt", b"caf\xe9\n");

    let before = course.every_file();
    let reading = course.read_everything(&base);
    let again = course.read(&base, only(&["windows.txt"]), Some(&reading));
    assert_eq!(again, reading);
    let change = &reading.files["windows.txt"].change;
    let folder = course.folder.path();
    let diff = file_diff::read(course.copies.git(), folder, &base, NewSide::OnDisk, change);
    assert!(diff.unwrap().patch.contains("+one"));
    assert_eq!(course.every_file(), before);
    assert!(!ran.exists());
}

#[test]
fn a_changed_line_shows_with_no_filter_and_its_own_bytes() {
    let (course, base) = Course::with(&[
        (".gitattributes", "*.md filter=lfs text\n"),
        ("notes.md", "one\r\ntwo\r\n"),
    ]);
    course.write("notes.md", "one\r\n2\r\n");
    let reading = course.read_everything(&base);
    let change = &reading.files["notes.md"].change;
    assert_eq!((change.added, change.removed), (1, 1));
    let folder = course.folder.path();
    let diff = file_diff::read(course.copies.git(), folder, &base, NewSide::OnDisk, change);
    let diff = diff.unwrap();
    assert_eq!(diff.no_text, None);
    assert!(diff.patch.contains("-two\r\n+2\r\n"), "{}", diff.patch);
}
