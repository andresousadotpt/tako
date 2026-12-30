use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::process::Command;

use super::*;
use crate::config::GIT;
use crate::git::LOCAL_LIMIT;
use crate::git::test_repo::{self, git_in};

const HASH: &str = "0a1b2c";
const PRIVATE: u32 = 0o700;

struct Course {
    home: tempfile::TempDir,
    folder: tempfile::TempDir,
    copies: Copies,
}

impl Course {
    fn new() -> Course {
        Course::with_git(&test_repo::git_of(Path::new(GIT)))
    }

    fn with_git(git: &Git) -> Course {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let session = SessionId("course".to_string());
        let copies = Copies::new(git, home.path(), &session, folder.path(), HASH);
        Course {
            home,
            folder,
            copies,
        }
    }

    fn with_limits(limits: Limits) -> Course {
        let course = Course::new();
        Course {
            copies: course.copies.with_limits(limits),
            ..course
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn store(&self) -> PathBuf {
        let sessions = self.home.path().join(SESSIONS);
        sessions.join("course").join(COPIES).join(HASH)
    }

    fn save(&self) -> Save {
        self.copies.save().unwrap()
    }

    fn saved(&self, commit: &str) -> Vec<String> {
        let list = ["ls-tree", "-r", "-z", "--name-only", commit];
        let printed = self.copies.git().read(self.folder.path(), &list).unwrap();
        let printed = String::from_utf8(printed).unwrap();
        printed.split_terminator('\0').map(str::to_string).collect()
    }

    fn saved_text(&self, commit: &str, name: &str) -> String {
        let show = ["show", &format!("{commit}:{name}")];
        let shown = self.copies.git().read(self.folder.path(), &show).unwrap();
        String::from_utf8(shown).unwrap()
    }

    fn put_back(&self, commit: &str) {
        let restore = ["restore", "--source", commit, "--worktree", "--", "."];
        let git = self.copies.git();
        git.write(self.folder.path(), &restore, LOCAL_LIMIT)
            .unwrap();
    }
}

fn left_out(save: &Save) -> Vec<(&str, WhyLeftOut)> {
    let left_out = save.left_out.iter();
    left_out
        .map(|one| (one.path.to_str().unwrap(), one.why))
        .collect()
}

fn small_limits() -> Limits {
    Limits {
        files: 3,
        bytes: 100,
        bytes_of_a_file: 60,
        deadline: None,
    }
}

fn holds_too_much(course: &Course) -> bool {
    matches!(course.copies.save(), Err(CantSave::HoldsTooMuch))
}

#[test]
fn a_save_keeps_the_folder_as_it_was() {
    let course = Course::new();
    course.write("notes.md", "one\n");
    course.write("week-1/old.py", "pass\n");
    let first = course.save();
    assert!(first.is_first);
    assert_eq!(course.saved(&first.commit), ["notes.md", "week-1/old.py"]);

    course.write("notes.md", "two\n");
    course.write("week-1/new.py", "pass\n");
    fs::remove_file(course.path("week-1/old.py")).unwrap();
    let second = course.save();
    assert!(!second.is_first);
    assert_eq!(course.saved(&second.commit), ["notes.md", "week-1/new.py"]);
    assert_eq!(course.saved_text(&first.commit, "notes.md"), "one\n");
    assert_eq!(course.saved_text(&second.commit, "notes.md"), "two\n");
}

#[test]
fn a_save_with_no_change_is_the_last_one() {
    let course = Course::new();
    let empty = course.save();
    assert!(course.saved(&empty.commit).is_empty());
    course.write("notes.md", "one\n");
    let first = course.save();
    let second = course.save();
    assert_eq!(first.commit, second.commit);
    assert_ne!(first.commit, empty.commit);
}

#[test]
fn only_you_can_read_the_store_and_the_folder_gets_nothing() {
    let course = Course::new();
    course.write("notes.md", "one\n");
    course.save();
    let store = course.store();
    for folder in [store.as_path(), store.parent().unwrap()] {
        let mode = fs::metadata(folder).unwrap().mode() & 0o777;
        assert_eq!(mode, PRIVATE, "{}", folder.display());
    }
    let in_the_folder: Vec<_> = fs::read_dir(course.folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(in_the_folder, ["notes.md"]);
    let next_to_it = fs::read_dir(store.parent().unwrap()).unwrap();
    assert_eq!(next_to_it.count(), 1);
}

#[test]
fn every_byte_the_mode_and_a_link_come_back() {
    let course = Course::new();
    let files: [(&str, &[u8]); 5] = [
        ("windows.txt", b"one\r\ntwo\r\n"),
        ("mixed.txt", b"one\r\ntwo\nthree\r"),
        ("utf-16.txt", b"\xff\xfeo\x00n\x00e\x00\n\x00"),
        ("latin-1.txt", b"caf\xe9 $Id$\n"),
        ("run.sh", b"#!/bin/sh\necho hi\n"),
    ];
    for (name, bytes) in files {
        course.write(name, bytes);
    }
    let attributes =
        "* text=auto ident\n*.txt eol=lf\nutf-16.txt text working-tree-encoding=UTF-16\n";
    course.write(".gitattributes", attributes);
    fs::set_permissions(course.path("run.sh"), Permissions::from_mode(0o755)).unwrap();
    symlink("windows.txt", course.path("link.txt")).unwrap();
    let save = course.save();

    for entry in fs::read_dir(course.folder.path()).unwrap() {
        fs::remove_file(entry.unwrap().path()).unwrap();
    }
    course.put_back(&save.commit);

    for (name, bytes) in files {
        assert_eq!(fs::read(course.path(name)).unwrap(), bytes, "{name}");
    }
    let mode = |name: &str| fs::metadata(course.path(name)).unwrap().mode() & 0o111;
    assert_eq!((mode("run.sh"), mode("mixed.txt")), (0o111, 0));
    let link = fs::read_link(course.path("link.txt")).unwrap();
    assert_eq!(link, Path::new("windows.txt"));
}

#[test]
fn a_name_with_any_letters_is_saved_as_it_is() {
    let course = Course::new();
    let names = [
        "a\nb.txt",
        "cafe\u{301}.md",
        "git~1",
        "wei rd\"'\\.txt",
        "-n",
        ":(top)x",
    ];
    for name in names {
        course.write(name, "x\n");
    }
    let mut saved = course.saved(&course.save().commit);
    saved.sort();
    let mut expected = names.map(str::to_string);
    expected.sort();
    assert_eq!(saved, expected);
}

#[test]
fn a_file_that_is_too_large_is_left_out_with_its_size() {
    let course = Course::with_limits(small_limits());
    course.write("video.mp4", [0; 61]);
    course.write("notes.md", [b'a'; 60]);
    let save = course.save();
    assert_eq!(course.saved(&save.commit), ["notes.md"]);
    let too_large = WhyLeftOut::TooLarge { bytes: 61 };
    assert_eq!(left_out(&save), [("video.mp4", too_large)]);
}

#[test]
fn a_file_that_grows_too_large_keeps_its_last_copy() {
    let course = Course::with_limits(small_limits());
    course.write("data.csv", "small\n");
    let first = course.save();
    course.write("data.csv", [b'a'; 61]);
    let second = course.save();
    assert_eq!(first.commit, second.commit);
    let too_large = WhyLeftOut::TooLarge { bytes: 61 };
    assert_eq!(left_out(&second), [("data.csv", too_large)]);
}

#[test]
fn names_that_often_hold_secrets_are_left_out() {
    let course = Course::new();
    let secrets = [
        ".ENV",
        ".env.local",
        ".netrc",
        ".npmrc",
        "certs/Server.PEM",
        "certs/server.key",
        "credentials.json",
        "id_ed25519",
        "id_rsa.pub",
    ];
    for name in secrets {
        course.write(name, "secret\n");
    }
    course.write("credentials/readme.md", "how to sign in\n");
    course.write("keyboard.md", "keys\n");
    let save = course.save();
    let saved = course.saved(&save.commit);
    assert_eq!(saved, ["credentials/readme.md", "keyboard.md"]);
    let expected = secrets.map(|name| (name, WhyLeftOut::OftenHoldsSecrets));
    assert_eq!(left_out(&save), expected);
}

#[test]
fn a_repo_inside_the_folder_is_left_out() {
    let course = Course::new();
    course.write("notes.md", "one\n");
    course.write("libs/parser/main.py", "pass\n");
    git_in(&course.path("libs/parser"), &["init", "-q"]);
    course.write("worktree/.git", "gitdir: /somewhere\n");
    course.write("worktree/main.py", "pass\n");
    let save = course.save();
    assert_eq!(course.saved(&save.commit), ["notes.md"]);
    let repos = ["libs/parser", "worktree"].map(|repo| (repo, WhyLeftOut::RepoOfItsOwn));
    assert_eq!(left_out(&save), repos);
}

#[test]
fn a_folder_that_becomes_a_repo_keeps_its_last_copy() {
    let course = Course::new();
    course.write("lib/main.py", "pass\n");
    let first = course.save();
    git_in(&course.path("lib"), &["init", "-q"]);
    course.write("lib/main.py", "changed\n");
    let second = course.save();
    assert_eq!(first.commit, second.commit);
    assert_eq!(left_out(&second), [("lib", WhyLeftOut::RepoOfItsOwn)]);
}

#[test]
fn what_gitignore_lists_is_left_out_and_not_named() {
    let course = Course::new();
    course.write(".gitignore", "*.log\nbuilt/\n");
    course.write("week-1/.gitignore", "!keep.log\n");
    course.write("debug.log", "x\n");
    course.write("built/.env", "x\n");
    course.write("week-1/keep.log", "x\n");
    let save = course.save();
    let expected = [".gitignore", "week-1/.gitignore", "week-1/keep.log"];
    assert_eq!(course.saved(&save.commit), expected);
    assert!(save.left_out.is_empty());
}

#[test]
fn a_saved_file_stays_saved_when_gitignore_lists_it_later() {
    let course = Course::new();
    course.write("run.log", "one\n");
    course.save();
    course.write(".gitignore", "*.log\n");
    course.write("run.log", "two\n");
    let save = course.save();
    assert_eq!(course.saved_text(&save.commit, "run.log"), "two\n");
}

#[test]
fn known_build_folders_are_left_out_and_not_named() {
    let course = Course::new();
    course.write(".gitignore", "!target/\n");
    for folder in ["node_modules", "target", ".venv", "__pycache__"] {
        course.write(&format!("week-1/{folder}/.env"), "x\n");
    }
    course.write("week-1/.DS_Store", "x\n");
    course.write("docs/target", "a file\n");
    let save = course.save();
    assert_eq!(course.saved(&save.commit), [".gitignore", "docs/target"]);
    assert!(save.left_out.is_empty());
}

#[test]
fn a_file_tako_cant_read_is_left_out() {
    let course = Course::new();
    course.write("notes.md", "one\n");
    let file = course.write("closed.md", "one\n");
    course.write("closed/notes.md", "one\n");
    let first = course.save();
    let folder = course.path("closed");
    for closed in [&file, &folder] {
        fs::set_permissions(closed, Permissions::from_mode(0o000)).unwrap();
    }
    let second = course.save();
    fs::set_permissions(&folder, Permissions::from_mode(PRIVATE)).unwrap();
    assert_eq!(first.commit, second.commit);
    let closed = ["closed", "closed.md"].map(|path| (path, WhyLeftOut::CantRead));
    assert_eq!(left_out(&second), closed);
}

#[test]
fn a_pipe_doesnt_stop_a_save() {
    let course = Course::new();
    course.write("notes.md", "one\n");
    let pipe = course.path("pipe");
    let made = Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let save = course.save();
    assert_eq!(course.saved(&save.commit), ["notes.md"]);
}

#[test]
fn more_files_than_the_limit_are_too_much() {
    let course = Course::with_limits(small_limits());
    for name in ["a", "b", ".env"] {
        course.write(name, "x\n");
    }
    course.save();
    course.write("c", "x\n");
    assert!(holds_too_much(&course));
}

#[test]
fn more_bytes_than_the_limit_are_too_much() {
    let course = Course::with_limits(small_limits());
    course.write("a", [0; 50]);
    course.write("b", [0; 50]);
    course.write("large", [0; 200]);
    course.save();
    course.write("b", [0; 51]);
    assert!(holds_too_much(&course));
    assert!(!holds_too_much(&Course::with_limits(small_limits())));
}

#[test]
fn too_much_makes_no_store() {
    let course = Course::with_limits(Limits {
        files: 0,
        ..small_limits()
    });
    course.write("a", "x\n");
    assert!(holds_too_much(&course));
    assert!(!course.store().exists());
}

fn git_with_your_settings(your_home: &Path) -> Git {
    let hooks = your_home.join("hooks");
    fs::create_dir(&hooks).unwrap();
    let program = |path: PathBuf, text: String| {
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        path
    };
    let ran = your_home.join("ran");
    let leaves_a_mark = format!("#!/bin/sh\ntouch '{}'\ncat\n", ran.display());
    for hook in [
        "pre-commit",
        "post-commit",
        "reference-transaction",
        "post-index-change",
    ] {
        program(hooks.join(hook), leaves_a_mark.clone());
    }
    let filter = program(your_home.join("filter"), leaves_a_mark);
    let settings = format!(
        "[core]\n\thooksPath = {hooks}\n\tautocrlf = input\n[init]\n\ttemplateDir = {hooks}\n[filter \"mark\"]\n\tclean = {filter}\n\tsmudge = {filter}\n\trequired = true\n",
        hooks = hooks.display(),
        filter = filter.display(),
    );
    fs::write(your_home.join(".gitconfig"), settings).unwrap();
    let git = program(
        your_home.join("git"),
        format!(
            "#!/bin/sh\nunset XDG_CONFIG_HOME\nexport HOME='{}'\nexec {GIT} \"$@\"\n",
            your_home.display()
        ),
    );
    test_repo::git_of(&git)
}

#[test]
fn no_filter_and_no_hook_of_yours_runs() {
    let your_home = tempfile::tempdir().unwrap();
    let git = git_with_your_settings(your_home.path());
    let ran = your_home.path().join("ran");
    let course = Course::with_git(&git);
    course.write(".gitattributes", "*.md filter=mark\n");
    course.write("notes.md", "one\r\n");
    let save = course.save();
    course.write("notes.md", "two\r\n");
    course.save();
    course.put_back(&save.commit);
    assert_eq!(fs::read(course.path("notes.md")).unwrap(), b"one\r\n");
    assert!(!ran.exists());

    git_in(course.folder.path(), &["init", "-q"]);
    git.write(course.folder.path(), &["add", "notes.md"], LOCAL_LIMIT)
        .unwrap();
    assert!(ran.exists(), "the same settings run a filter in a repo");
}

#[test]
fn a_repo_with_no_commit_keeps_its_own_git_folder_as_it_is() {
    let course = Course::new();
    git_in(course.folder.path(), &["init", "-q"]);
    course.write("notes.md", "one\n");
    git_in(course.folder.path(), &["add", "notes.md"]);
    let index = fs::read(course.path(".git/index")).unwrap();
    let save = course.save();
    assert_eq!(course.saved(&save.commit), ["notes.md"]);
    assert!(save.left_out.is_empty());
    assert_eq!(fs::read(course.path(".git/index")).unwrap(), index);
    assert!(!course.path(".git/refs/heads/main").exists());
}

#[test]
fn a_folder_that_turns_into_a_link_or_a_file_is_saved_as_one() {
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("a.md"), "outside\n").unwrap();
    let course = Course::new();
    course.write("one/a.md", "one\n");
    course.write("two/a.md", "two\n");
    course.write("three", "three\n");
    course.save();
    for folder in ["one", "two"] {
        fs::remove_dir_all(course.path(folder)).unwrap();
    }
    symlink(outside.path(), course.path("one")).unwrap();
    course.write("two", "now a file\n");
    fs::remove_file(course.path("three")).unwrap();
    course.write("three/a.md", "now a folder\n");
    let save = course.save();
    assert_eq!(course.saved(&save.commit), ["one", "three/a.md", "two"]);
}

#[test]
fn a_new_case_in_a_name_is_one_file() {
    let course = Course::new();
    course.write("Notes.md", "one\n");
    course.save();
    fs::rename(course.path("Notes.md"), course.path("notes.md")).unwrap();
    let save = course.save();
    assert_eq!(course.saved(&save.commit), ["notes.md"]);
}

#[test]
fn a_lock_from_a_stopped_git_doesnt_stop_a_save() {
    let course = Course::new();
    course.write("notes.md", "one\n");
    course.save();
    fs::write(course.store().join("index.lock"), "").unwrap();
    course.write("notes.md", "two\n");
    let save = course.save();
    assert_eq!(course.saved_text(&save.commit, "notes.md"), "two\n");
}

#[test]
fn a_broken_store_starts_again() {
    for broken in ["HEAD", "index", "objects"] {
        let course = Course::new();
        course.write("notes.md", "one\n");
        course.save();
        let part = course.store().join(broken);
        if part.is_dir() {
            fs::remove_dir_all(&part).unwrap();
            fs::create_dir(&part).unwrap();
        } else {
            fs::write(&part, "not git's\n").unwrap();
        }
        course.write("new.md", "two\n");
        let save = course.save();
        assert!(save.is_first, "{broken}");
        assert_eq!(course.saved(&save.commit), ["new.md", "notes.md"]);
    }
}

#[test]
fn a_folder_thats_gone_keeps_its_copies() {
    let course = Course::new();
    course.write("notes.md", "one\n");
    let save = course.save();
    fs::remove_dir_all(course.folder.path()).unwrap();
    let failed = course.copies.save();
    assert!(matches!(
        failed,
        Err(CantSave::Failed(GitError::Files(error))) if error.kind() == io::ErrorKind::NotFound
    ));
    fs::create_dir(course.folder.path()).unwrap();
    course.put_back(&save.commit);
    assert_eq!(fs::read(course.path("notes.md")).unwrap(), b"one\n");
}

#[test]
fn a_read_of_the_folder_gives_up_at_its_deadline() {
    let course = Course::new();
    let git = course.copies.git().clone();
    assert!(course.copies.tree_now(&git).is_ok());
    let late = git.clone().until(Instant::now());
    assert!(course.copies.tree_now(&late).is_err());
    let _saving = course.copies.one_at_a_time();
    let soon = git.until(Instant::now() + TURN_POLL);
    assert!(course.copies.tree_now(&soon).is_err());
}
