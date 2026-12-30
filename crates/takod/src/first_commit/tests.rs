use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use tako_protocol::first_commit::{FirstCommitRow, WhyNotCommitted};
use tempfile::TempDir;

use super::files::FolderFiles;
use super::*;
use crate::config::GIT;
use crate::git::Git;
use crate::git::test_repo;

const YOUR_SETTINGS: &str = "[user]\n\tname = You\n\temail = you@example.com\n";

type Change = fn(&Course);

struct Course {
    root: TempDir,
    git: Git,
}

impl Course {
    fn new() -> Course {
        Course::with_settings(YOUR_SETTINGS)
    }

    fn with_settings(settings: &str) -> Course {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("course")).unwrap();
        fs::write(root.path().join("settings"), settings).unwrap();
        let git = root.path().join("git");
        let course = Course {
            git: test_repo::git_of(&git),
            root,
        };
        course.use_git("");
        course
    }

    fn use_git(&self, first: &str) {
        let settings = self.root.path().join("settings");
        let script = format!(
            "#!/bin/sh\n: \"${{GIT_CONFIG_GLOBAL:={}}}\"\nexport GIT_CONFIG_GLOBAL GIT_CONFIG_NOSYSTEM=1\n{first}\nexec {GIT} \"$@\"\n",
            settings.display()
        );
        let program = self.root.path().join("git");
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn path(&self) -> PathBuf {
        self.root.path().canonicalize().unwrap().join("course")
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn write_program(&self, path: &str, text: &str) {
        self.write(path, text);
        let program = self.path().join(path);
        fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn look(&self) -> Result<FolderFiles, CantMake> {
        look(&self.git, &self.path(), None)
    }

    fn rows(&self) -> Vec<FirstCommitRow> {
        self.look().unwrap().rows()
    }

    fn shown(&self) -> Vec<(String, Option<WhyNotCommitted>)> {
        let rows = self.rows().into_iter();
        rows.map(|row| (row.path, row.why_not)).collect()
    }

    fn unchecked(&self) -> Vec<String> {
        let rows = self.rows().into_iter();
        let unchecked = rows.filter(|row| row.why_not.is_some());
        unchecked.map(|row| row.path).collect()
    }

    fn make(&self, leave_out: &[&str]) -> Result<(), CantMake> {
        let revision = self.look()?.revision;
        self.make_with(leave_out, &revision)
    }

    fn make_with(&self, leave_out: &[&str], revision: &str) -> Result<(), CantMake> {
        let leave_out: Vec<String> = leave_out.iter().map(ToString::to_string).collect();
        make(&Make {
            git: &self.git,
            folder: &self.path(),
            leave_out: &leave_out,
            revision,
        })
    }

    fn make_as_shown(&self) {
        let unchecked = self.unchecked();
        let unchecked: Vec<&str> = unchecked.iter().map(String::as_str).collect();
        self.make(&unchecked).unwrap();
    }

    fn run(&self, args: &[&str]) -> String {
        let mut command = Command::new(GIT);
        crate::git::ignore_inherited_repo(&mut command);
        let done = command
            .arg("-C")
            .arg(self.path())
            .args(args)
            .env("GIT_CONFIG_GLOBAL", self.root.path().join("settings"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
        String::from_utf8(done.stdout).unwrap()
    }

    fn committed(&self) -> Vec<String> {
        let listed = self.run(&["ls-tree", "-r", "-z", "--name-only", "HEAD"]);
        let names = listed.split('\0').filter(|name| !name.is_empty());
        names.map(str::to_string).collect()
    }

    fn status(&self) -> String {
        self.run(&["status", "--porcelain", "--untracked-files=all"])
    }

    fn everything(&self) -> Vec<(PathBuf, u32, Vec<u8>)> {
        let mut found = Vec::new();
        list(&self.path(), &mut found);
        found.sort();
        found
    }
}

fn list(folder: &Path, found: &mut Vec<(PathBuf, u32, Vec<u8>)>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let metadata = fs::symlink_metadata(&path).unwrap();
        let bytes = if metadata.is_file() {
            fs::read(&path).unwrap()
        } else {
            Vec::new()
        };
        if metadata.is_dir() {
            list(&path, found);
        }
        found.push((path, metadata.mode(), bytes));
    }
}

fn without_objects(found: Vec<(PathBuf, u32, Vec<u8>)>) -> Vec<(PathBuf, u32, Vec<u8>)> {
    let is_an_object = |path: &Path| path.to_string_lossy().contains(".git/objects/");
    let kept = found.into_iter();
    kept.filter(|(path, _, _)| !is_an_object(path)).collect()
}

#[test]
fn the_card_lists_top_folders_then_files_then_what_isnt_checked() {
    let course = Course::new();
    course.write("notes.md", "four");
    course.write("src/a.rs", "a");
    course.write("src/deep/b.rs", "bb");
    course.write("src/.env", "KEY=1");
    course.write(".env", "KEY=1");
    course.write("ignored.log", "log");
    course.write(".gitignore", "*.log\n");
    course.write("app/node_modules/x/index.js", "x");
    course.write(".DS_Store", "x");
    fs::File::create(course.path().join("big.bin"))
        .unwrap()
        .set_len(11 * 1024 * 1024)
        .unwrap();
    let expected = [
        ("src/", None),
        (".gitignore", None),
        ("notes.md", None),
        (".env", Some(WhyNotCommitted::OftenHoldsSecrets)),
        ("big.bin", Some(WhyNotCommitted::TooLarge)),
        ("src/.env", Some(WhyNotCommitted::OftenHoldsSecrets)),
        (".DS_Store", Some(WhyNotCommitted::MadeByTools)),
        ("app/node_modules/", Some(WhyNotCommitted::MadeByTools)),
    ];
    assert_eq!(
        course.shown(),
        expected.map(|(path, why)| (path.to_string(), why))
    );
    let rows = course.rows();
    let src = rows.iter().find(|row| row.path == "src/").unwrap();
    assert_eq!((src.files, src.bytes), (2, 3));
}

#[test]
fn looking_changes_nothing() {
    let course = Course::new();
    course.write("notes.md", "one");
    let before = course.everything();
    let look = course.look().unwrap().first_commit();
    assert!(!look.has_git);
    assert_eq!(course.everything(), before);
}

#[test]
fn the_first_commit_has_exactly_what_was_checked() {
    let course = Course::new();
    course.write("notes.md", "one");
    course.write("src/a.rs", "a");
    course.write("drafts/a.md", "a");
    course.write(".env", "KEY=1");
    course.write("node_modules/x.js", "x");
    course.write_program("run.sh", "#!/bin/sh\n");
    course.make(&["drafts/", ".env", "node_modules/"]).unwrap();
    assert_eq!(
        course.committed(),
        [".gitignore", "notes.md", "run.sh", "src/a.rs"]
    );
    let ignored = fs::read_to_string(course.path().join(".gitignore")).unwrap();
    assert_eq!(ignored, "/.env\n/drafts/\nnode_modules/\n");
    assert_eq!(course.status(), "");
    let log = course.run(&["log", "--format=%an %ae %cn %s"]);
    assert_eq!(log.trim(), "You you@example.com You First commit");
    assert!(
        course
            .run(&["ls-tree", "HEAD", "run.sh"])
            .starts_with("100755")
    );
    course.run(&["fsck", "--strict"]);
}

#[test]
fn a_secret_file_you_check_is_in_the_commit() {
    let course = Course::new();
    course.write(".env", "KEY=1");
    course.make(&[]).unwrap();
    assert_eq!(course.committed(), [".env"]);
    assert!(!course.path().join(".gitignore").exists());
}

#[test]
fn an_empty_folder_gets_an_empty_commit() {
    let course = Course::new();
    course.make(&[]).unwrap();
    assert!(course.committed().is_empty());
    assert_eq!(course.run(&["rev-list", "--count", "HEAD"]).trim(), "1");
}

#[test]
fn strange_names_are_committed_or_ignored_and_nothing_else_is() {
    let names = [
        "#a", "!a", " a", "a ", "a  ", "*", "?", "[a]", "a\\", "-a", "\"a\"", "h\u{e9}", "a\nb",
        "a\tb",
    ];
    let course = Course::new();
    course.write("kept", "kept");
    for name in names {
        course.write(name, name);
        course.write(&format!("in {name}/file"), name);
    }
    course.make(&[]).unwrap();
    assert_eq!(course.committed().len(), 2 * names.len() + 1);
    assert_eq!(course.status(), "");

    let course = Course::new();
    course.write("kept", "kept");
    for name in names {
        course.write(name, name);
        course.write(&format!("in {name}/file"), name);
    }
    let rows: Vec<String> = course.rows().into_iter().map(|row| row.path).collect();
    let left_out: Vec<&str> = rows
        .iter()
        .map(String::as_str)
        .filter(|row| *row != "kept")
        .collect();
    assert_eq!(left_out.len(), 2 * names.len());
    course.make(&left_out).unwrap();
    assert_eq!(course.committed(), [".gitignore", "kept"]);
    assert_eq!(course.status(), "");
}

#[test]
fn gitignore_is_only_added_to() {
    let course = Course::new();
    course.write(".gitignore", "*.log\r\n# mine");
    course.write("a.txt", "a");
    let path = course.path().join(".gitignore");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    course.make(&["a.txt"]).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "*.log\r\n# mine\n/a.txt\n"
    );
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
    assert_eq!(course.committed(), [".gitignore"]);
    assert_eq!(course.status(), "");
}

#[test]
fn a_gitignore_you_leave_out_is_changed_and_not_committed() {
    let course = Course::new();
    course.write(".gitignore", "*.log\n");
    course.write("a.txt", "a");
    course.make(&[".gitignore"]).unwrap();
    assert_eq!(course.committed(), ["a.txt"]);
    let text = fs::read_to_string(course.path().join(".gitignore")).unwrap();
    assert_eq!(text, "*.log\n/.gitignore\n");
    assert_eq!(course.status(), "");
}

#[test]
fn a_gitignore_that_is_a_link_stays_as_it_is() {
    let course = Course::new();
    let outside = course.root.path().join("outside");
    fs::write(&outside, "").unwrap();
    symlink(&outside, course.path().join(".gitignore")).unwrap();
    course.write("a.txt", "a");
    let before = course.everything();
    let refused = course.make(&["a.txt"]);
    assert!(matches!(refused, Err(CantMake::GitignoreIsNoFile)));
    assert_eq!(course.everything(), before);
    assert_eq!(fs::read_to_string(&outside).unwrap(), "");
}

#[test]
fn a_change_after_the_card_makes_nothing() {
    let changes: [(&str, Change); 6] = [
        ("a new file", |course| course.write("new.txt", "new")),
        ("a new secret", |course| course.write("src/.env", "KEY=1")),
        ("an edit", |course| course.write("src/a.rs", "b")),
        ("a file that's gone", |course| {
            fs::remove_file(course.path().join("src/a.rs")).unwrap();
        }),
        ("a new .gitignore", |course| {
            course.write(".gitignore", "x\n")
        }),
        ("a repo", |course| {
            course.run(&["init", "--quiet"]);
        }),
    ];
    for (what, change) in changes {
        let course = Course::new();
        course.write("src/a.rs", "a");
        course.write("notes.md", "one");
        let revision = course.look().unwrap().revision;
        change(&course);
        let before = course.everything();
        let made = course.make_with(&[], &revision);
        if what != "a repo" {
            assert!(matches!(made, Err(CantMake::Changed)), "{what}: {made:?}");
            assert_eq!(course.everything(), before, "{what}");
        }
    }
}

#[test]
fn a_change_while_git_works_makes_nothing() {
    let steps = [
        "init",
        "update-index",
        "write-tree",
        "commit-tree",
        "update-ref",
    ];
    for step in steps {
        let course = Course::new();
        course.write("notes.md", "one");
        let revision = course.look().unwrap().revision;
        let late = course.path().join("late.txt");
        course.use_git(&format!(
            "case \" $* \" in *\" {step} \"*) echo late > '{}';; esac",
            late.display()
        ));
        let made = course.make_with(&[], &revision);
        assert!(matches!(made, Err(CantMake::Changed)), "{step}: {made:?}");
        let names: Vec<PathBuf> = course.everything().into_iter().map(|one| one.0).collect();
        let expected = ["late.txt", "notes.md"].map(|name| course.path().join(name));
        assert_eq!(names, expected, "{step}");
    }
}

#[test]
fn a_git_that_fails_at_any_step_leaves_the_folder_as_it_was() {
    let steps = [
        "init",
        "var",
        "update-index",
        "hash-object",
        "write-tree",
        "commit-tree",
        "update-ref",
    ];
    for has_a_repo in [false, true] {
        for step in steps {
            let course = Course::new();
            course.write("notes.md", "one");
            course.write("left.md", "one");
            course.write(".gitignore", "*.log");
            if has_a_repo {
                course.run(&["init", "--quiet"]);
                course.run(&["add", "left.md"]);
            }
            let revision = course.look().unwrap().revision;
            let before = without_objects(course.everything());
            course.use_git(&format!(
                "case \" $* \" in *\" {step} \"*) echo 'fatal: No space left on device' >&2; exit 128;; esac"
            ));
            let made = course.make_with(&["left.md"], &revision);
            assert!(made.is_err(), "{step}");
            let after = without_objects(course.everything());
            assert_eq!(after, before, "{step}, with a repo: {has_a_repo}");
            course.use_git("");
            course.make_with(&["left.md"], &revision).unwrap();
        }
    }
}

#[test]
fn nothing_of_yours_or_the_folders_runs() {
    let course = Course::with_settings(YOUR_SETTINGS);
    let marker = course.root.path().join("ran");
    let hooks = course.root.path().join("hooks");
    let template = course.root.path().join("template");
    let touch = format!("#!/bin/sh\ntouch '{}'\ncat\n", marker.display());
    for folder in [&hooks, &template.join("hooks")] {
        fs::create_dir_all(folder).unwrap();
        for name in [
            "reference-transaction",
            "post-index-change",
            "pre-commit",
            "post-commit",
        ] {
            let hook = folder.join(name);
            fs::write(&hook, &touch).unwrap();
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let program = hooks.join("reference-transaction");
    let program = program.display();
    let settings = format!(
        "{YOUR_SETTINGS}[core]\n\thooksPath = {}\n\tfsmonitor = {program}\n[init]\n\ttemplateDir = {}\n\tdefaultBranch = trunk\n[commit]\n\tgpgSign = true\n[gpg]\n\tprogram = {program}\n[filter \"bad\"]\n\tclean = {program}\n\tsmudge = {program}\n\tprocess = {program}\n\trequired = true\n",
        hooks.display(),
        template.display()
    );
    fs::write(course.root.path().join("settings"), settings).unwrap();
    course.write(".gitattributes", "* filter=bad\n");
    course.write("notes.md", "one");
    course.write("a.txt", "a");
    course.make(&["a.txt"]).unwrap();
    assert!(!marker.exists());
    assert!(!course.path().join(".git/hooks").exists());
    let branch = fs::read_to_string(course.path().join(".git/HEAD")).unwrap();
    assert_eq!(branch, "ref: refs/heads/trunk\n");
}

#[test]
fn hooks_and_filters_of_a_repo_with_no_commit_dont_run() {
    let course = Course::new();
    let marker = course.root.path().join("ran");
    let touch = format!("#!/bin/sh\ntouch '{}'\ncat\n", marker.display());
    course.run(&["init", "--quiet"]);
    for name in ["reference-transaction", "post-index-change", "post-commit"] {
        course.write_program(&format!(".git/hooks/{name}"), &touch);
    }
    let program = course.path().join(".git/hooks/post-commit");
    let program = program.display().to_string();
    course.run(&["config", "filter.bad.clean", &program]);
    course.run(&["config", "core.fsmonitor", &program]);
    course.write(".gitattributes", "* filter=bad\n");
    course.write("notes.md", "one");
    fs::remove_file(&marker).ok();
    course.make(&[]).unwrap();
    assert!(!marker.exists());
    assert_eq!(course.committed(), [".gitattributes", "notes.md"]);
}

#[test]
fn no_name_in_git_makes_nothing() {
    let course = Course::with_settings("");
    course.write("notes.md", "one");
    let before = course.everything();
    let made = course.make(&[]);
    assert!(matches!(made, Err(CantMake::NoNameInGit)), "{made:?}");
    assert_eq!(course.everything(), before);
}

#[test]
fn a_name_set_only_in_the_repo_counts() {
    let course = Course::with_settings("");
    course.run(&["init", "--quiet"]);
    course.run(&["config", "user.name", "Me"]);
    course.run(&["config", "user.email", "me@example.com"]);
    course.write("notes.md", "one");
    course.make(&[]).unwrap();
    let log = course.run(&["log", "--format=%an %ae"]);
    assert_eq!(log.trim(), "Me me@example.com");
}

#[test]
fn a_repo_with_no_commit_keeps_all_but_its_index() {
    let course = Course::new();
    course.run(&["init", "--quiet", "--initial-branch=start"]);
    course.run(&["remote", "add", "origin", "https://example.com/acme/api"]);
    course.write("staged.txt", "staged");
    course.write("notes.md", "one");
    course.run(&["add", "staged.txt"]);
    course.write(".git/info/exclude", "private.txt\n");
    course.write("private.txt", "x");
    let config = fs::read(course.path().join(".git/config")).unwrap();
    assert!(course.look().unwrap().first_commit().has_git);
    course.make(&["staged.txt"]).unwrap();
    assert_eq!(course.committed(), [".gitignore", "notes.md"]);
    assert_eq!(course.status(), "");
    assert_eq!(fs::read(course.path().join(".git/config")).unwrap(), config);
    assert_eq!(course.run(&["branch", "--show-current"]).trim(), "start");
    assert_eq!(course.run(&["remote"]).trim(), "origin");
    course.run(&["fsck", "--strict"]);
}

#[test]
fn a_repo_with_long_hashes_stays_one() {
    let course = Course::new();
    course.run(&["init", "--quiet", "--object-format=sha256"]);
    course.write("notes.md", "one");
    course.make(&[]).unwrap();
    assert_eq!(course.run(&["rev-parse", "HEAD"]).trim().len(), 64);
    assert_eq!(course.status(), "");
}

#[test]
fn another_git_command_in_the_repo_stops_it() {
    let course = Course::new();
    course.run(&["init", "--quiet"]);
    course.write(".git/index.lock", "");
    course.write("notes.md", "one");
    let before = without_objects(course.everything());
    let made = course.make(&[]);
    assert!(matches!(made, Err(CantMake::GitIsBusy)), "{made:?}");
    assert_eq!(without_objects(course.everything()), before);
}

#[test]
fn a_repo_inside_the_folder_is_left_out_and_untouched() {
    for has_a_commit in [false, true] {
        let course = Course::new();
        course.write("notes.md", "one");
        course.write("lib/api/a.rs", "a");
        course.run(&["init", "--quiet", "lib/api"]);
        if has_a_commit {
            course.run(&["-C", "lib/api", "add", "."]);
            course.run(&["-C", "lib/api", "commit", "--quiet", "-m", "One"]);
        }
        let inside = |course: &Course| {
            let mut found = Vec::new();
            list(&course.path().join("lib"), &mut found);
            found.sort();
            found
        };
        let before = inside(&course);
        let expected = ("lib/api/".to_string(), Some(WhyNotCommitted::RepoOfItsOwn));
        assert_eq!(course.shown().last(), Some(&expected));
        course.make_as_shown();
        assert_eq!(course.committed(), [".gitignore", "notes.md"]);
        assert!(!course.run(&["ls-tree", "-r", "HEAD"]).contains("160000"));
        assert_eq!(course.status(), "");
        assert_eq!(inside(&course), before);
    }
}

#[test]
fn a_folder_inside_a_repo_with_no_commit_is_refused() {
    let course = Course::new();
    course.run(&["init", "--quiet", ".."]);
    course.write("notes.md", "one");
    let outer = course.path().parent().unwrap().to_path_buf();
    let refused = course.look().unwrap_err();
    assert!(matches!(refused, CantMake::InsideARepo(repo) if repo == outer));
}

#[test]
fn a_git_folder_that_leads_elsewhere_is_refused() {
    let course = Course::new();
    course.run(&["init", "--quiet", "../elsewhere"]);
    let git = course.path().join(".git");
    symlink("../elsewhere/.git", &git).unwrap();
    assert!(matches!(course.look(), Err(CantMake::LinksInGit)));
    fs::remove_file(&git).unwrap();
    fs::write(&git, "gitdir: ../elsewhere/.git\n").unwrap();
    assert!(matches!(course.look(), Err(CantMake::LinksInGit)));
    fs::remove_file(&git).unwrap();
    course.run(&["init", "--quiet"]);
    fs::remove_dir_all(git.join("objects")).unwrap();
    symlink("../../elsewhere/.git/objects", git.join("objects")).unwrap();
    assert!(matches!(course.look(), Err(CantMake::LinksInGit)));
}

#[test]
fn a_repo_with_a_commit_is_refused() {
    let course = Course::new();
    course.write("notes.md", "one");
    course.make(&[]).unwrap();
    assert!(matches!(course.make(&[]), Err(CantMake::AlreadyARepo)));
}

#[test]
fn a_link_is_committed_as_a_link() {
    let course = Course::new();
    let outside = course.root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("private.txt"), "private").unwrap();
    symlink(&outside, course.path().join("link")).unwrap();
    course.make(&[]).unwrap();
    assert_eq!(course.committed(), ["link"]);
    assert!(course.run(&["ls-tree", "HEAD"]).starts_with("120000"));
}

#[test]
fn a_folder_or_file_tako_cant_read_is_left_out() {
    let course = Course::new();
    course.write("notes.md", "one");
    course.write("closed/a.md", "one");
    course.write("closed.md", "one");
    let close = |mode| {
        for name in ["closed", "closed.md"] {
            let path = course.path().join(name);
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    close(0);
    let shown = course.shown();
    course.make_as_shown();
    close(0o755);
    let cant_read = Some(WhyNotCommitted::CantRead);
    assert_eq!(
        shown[1..],
        [
            ("closed/".to_string(), cant_read),
            ("closed.md".to_string(), cant_read),
        ]
    );
    assert_eq!(course.committed(), [".gitignore", "notes.md"]);
    assert_eq!(course.status(), "");
}

#[test]
fn your_global_ignore_file_counts() {
    let course = Course::new();
    let ignore = course.root.path().join("ignore");
    fs::write(&ignore, "*.tmp\n").unwrap();
    let settings = format!(
        "{YOUR_SETTINGS}[core]\n\texcludesFile = {}\n",
        ignore.display()
    );
    fs::write(course.root.path().join("settings"), settings).unwrap();
    course.write("notes.md", "one");
    course.write("a.tmp", "one");
    assert_eq!(course.shown(), [("notes.md".to_string(), None)]);
    course.make(&[]).unwrap();
    assert_eq!(course.committed(), ["notes.md"]);
}

#[test]
fn a_row_that_isnt_in_the_list_makes_nothing() {
    let course = Course::new();
    course.write("notes.md", "one");
    assert!(matches!(course.make(&["other.md"]), Err(CantMake::Changed)));
    assert!(!course.path().join(".git").exists());
}

#[test]
fn too_many_rows_are_refused() {
    let course = Course::new();
    for number in 0..2_001 {
        course.write(&format!("{number}.txt"), "");
    }
    assert!(matches!(course.look(), Err(CantMake::HoldsTooMuch)));
}

#[test]
fn windows_line_endings_follow_your_setting() {
    let settings = format!("{YOUR_SETTINGS}[core]\n\tautocrlf = input\n");
    let course = Course::with_settings(&settings);
    course.write("notes.md", "one\r\n");
    course.make(&[]).unwrap();
    assert_eq!(course.run(&["show", "HEAD:notes.md"]), "one\n");
    assert_eq!(
        fs::read(course.path().join("notes.md")).unwrap(),
        b"one\r\n"
    );
    assert_eq!(course.status(), "");
}
