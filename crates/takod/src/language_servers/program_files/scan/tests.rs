use std::os::unix::fs::symlink;

use super::*;

struct Repo {
    _folder: tempfile::TempDir,
    outside: PathBuf,
    root: PathBuf,
}

fn repo(files: &[(&str, &str)]) -> Repo {
    let folder = tempfile::tempdir().unwrap();
    let outside = fs::canonicalize(folder.path()).unwrap();
    let repo = Repo {
        root: outside.join("api"),
        outside,
        _folder: folder,
    };
    fs::create_dir(&repo.root).unwrap();
    for (path, text) in files {
        repo.write(path, text);
    }
    repo
}

impl Repo {
    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn link(&self, path: &str, target: &str) {
        symlink(target, self.root.join(path)).unwrap();
    }

    fn scan(&self) -> Found {
        scan(&self.root, &self.root).unwrap()
    }

    fn paths(&self) -> Vec<String> {
        self.scan().files.into_keys().collect()
    }

    fn problem(&self, path: &str) -> String {
        match self.scan().files.get(path) {
            Some(Content::Problem(problem)) => problem.clone(),
            other => panic!("{path} has no problem: {other:?}"),
        }
    }
}

#[test]
fn finds_each_program_file_in_any_folder() {
    let repo = repo(&[
        (".cargo/config.toml", ""),
        ("a/.cargo/config", ""),
        ("a/b/rust-toolchain.toml", ""),
        ("c/rust-toolchain", "stable"),
        ("target/rust-analyzer.toml", ""),
        ("src/main.rs", ""),
        ("config.toml", ""),
    ]);
    let expected = [
        ".cargo/config.toml",
        "a/.cargo/config",
        "a/b/rust-toolchain.toml",
        "c/rust-toolchain",
        "target/rust-analyzer.toml",
    ];
    assert_eq!(repo.paths(), expected);
    assert!(repo.scan().has_rust_analyzer_toml());
}

#[test]
fn another_text_or_another_file_gives_another_digest() {
    let repo = repo(&[("rust-toolchain", "stable")]);
    let first = repo.scan().digest();
    assert_eq!(repo.scan().digest(), first);
    repo.write("rust-toolchain", "nightly");
    let second = repo.scan().digest();
    repo.write("a/rust-toolchain", "nightly");
    let third = repo.scan().digest();
    assert_ne!(first, second);
    assert_ne!(second, third);
}

#[test]
fn a_file_that_a_cargo_config_includes_counts_through_the_whole_chain() {
    let repo = repo(&[
        (".cargo/config.toml", "include = ['one.toml']"),
        (
            ".cargo/one.toml",
            "include = [{ path = '../shared/two.toml' }]",
        ),
        ("shared/two.toml", "[build]\njobs = 1\n"),
        ("shared/three.toml", ""),
    ]);
    let expected = [".cargo/config.toml", ".cargo/one.toml", "shared/two.toml"];
    assert_eq!(repo.paths(), expected);
}

#[test]
fn configs_that_include_each_other_are_read_once() {
    let repo = repo(&[
        (".cargo/config.toml", "include = 'one.toml'"),
        (".cargo/one.toml", "include = '../.cargo/./config.toml'"),
    ]);
    assert_eq!(repo.paths(), [".cargo/config.toml", ".cargo/one.toml"]);
}

#[test]
fn an_included_file_that_isnt_there_counts_once_it_appears() {
    let repo = repo(&[(".cargo/config.toml", "include = '../later/one.toml'")]);
    let found = repo.scan();
    assert_eq!(found.files.len(), 1);
    assert!(found.is_touched_by(&repo.root.join("later/one.toml")));
    assert!(found.is_touched_by(&repo.root.join("later")));
    repo.write("later/one.toml", "");
    assert_eq!(repo.paths(), [".cargo/config.toml", "later/one.toml"]);
}

#[test]
fn an_included_file_outside_the_repo_is_a_problem() {
    let repo = repo(&[(
        ".cargo/config.toml",
        "include = ['../../one.toml', '../../two.toml']",
    )]);
    fs::write(repo.outside.join("one.toml"), "").unwrap();
    for name in ["one.toml", "two.toml"] {
        let shown = repo.outside.join(name).to_string_lossy().into_owned();
        let found = repo.scan();
        let problem = found
            .files
            .iter()
            .find(|(path, _)| path.ends_with(name))
            .map(|(_, content)| content.clone());
        assert_eq!(problem, Some(Content::problem(OUTSIDE)), "{shown}");
    }
}

#[test]
fn a_link_counts_with_the_text_it_points_to() {
    let repo = repo(&[("versions/one", "stable")]);
    repo.link("rust-toolchain", "versions/one");
    let found = repo.scan();
    assert_eq!(
        found.files["rust-toolchain"],
        Content::Text("stable".to_string())
    );
    assert!(found.is_touched_by(&repo.root.join("versions/one")));
}

#[test]
fn a_link_that_leaves_the_repo_or_points_nowhere_is_a_problem() {
    let repo = repo(&[]);
    fs::write(repo.outside.join("rust-toolchain"), "stable").unwrap();
    repo.link("rust-toolchain", "../rust-toolchain");
    repo.link("rust-analyzer.toml", "gone.toml");
    assert_eq!(repo.problem("rust-toolchain"), OUTSIDE);
    assert_eq!(repo.problem("rust-analyzer.toml"), BROKEN_LINK);
}

#[test]
fn a_linked_folder_counts_too() {
    let repo = repo(&[("settings/config.toml", ""), ("native/rust-toolchain", "")]);
    repo.link(".cargo", "settings");
    repo.link("same", "native");
    let expected = [".cargo/config.toml", "native/rust-toolchain"];
    assert_eq!(repo.paths(), expected);
    fs::create_dir(repo.outside.join("other")).unwrap();
    fs::write(repo.outside.join("other/rust-toolchain"), "").unwrap();
    repo.link("other", "../other");
    assert_eq!(repo.problem("other/rust-toolchain"), OUTSIDE);
}

#[test]
fn a_linked_cargo_folder_with_no_config_yet_is_watched() {
    let repo = repo(&[("settings/notes.md", "")]);
    repo.link(".cargo", "settings");
    let found = repo.scan();
    assert!(found.files.is_empty());
    assert!(found.is_touched_by(&repo.root.join("settings/config.toml")));
}

#[test]
fn a_name_in_another_case_counts_when_the_disk_ignores_case() {
    let repo = repo(&[("RUST-toolchain", "stable")]);
    let disk_ignores_case = repo.root.join("rust-toolchain").exists();
    assert_eq!(
        repo.paths().contains(&"rust-toolchain".to_string()),
        disk_ignores_case
    );
}

#[test]
fn a_file_tako_cant_show_is_a_problem() {
    let repo = repo(&[
        (".cargo/config.toml", "[build"),
        (
            "rust-toolchain.toml",
            &"#".repeat(usize::try_from(MOST_BYTES).unwrap() + 1),
        ),
    ]);
    fs::write(repo.root.join("rust-toolchain"), [0xff, 0xfe]).unwrap();
    assert_eq!(repo.problem(".cargo/config.toml"), NOT_TOML);
    assert_eq!(repo.problem("rust-toolchain.toml"), TOO_BIG);
    assert_eq!(repo.problem("rust-toolchain"), NOT_TEXT);
}

#[test]
fn a_problem_stays_when_the_same_file_is_reached_twice() {
    let repo = repo(&[
        (".cargo/config.toml", "include = ['../rust-toolchain']"),
        ("rust-toolchain", "stable"),
    ]);
    assert_eq!(repo.problem("rust-toolchain"), NOT_TOML);
}

#[test]
fn too_many_files_or_too_much_text_is_a_problem() {
    let many = repo(&[]);
    for number in 0..MOST_FILES + 5 {
        many.write(&format!("{number}/rust-toolchain"), "stable");
    }
    let found = many.scan();
    assert_eq!(found.files.len(), MOST_FILES + 1);
    assert!(
        found
            .files
            .values()
            .any(|content| *content == Content::problem(TOO_MANY))
    );
    let long = repo(&[]);
    for number in 0..4 {
        long.write(&format!("{number}/rust-toolchain"), &"\n".repeat(60_000));
    }
    let files = long.scan().files;
    assert!(
        files
            .values()
            .any(|content| *content == Content::problem(TOO_MANY))
    );
}

#[test]
fn only_a_change_that_can_matter_touches_the_program_files() {
    let repo = repo(&[
        ("a/rust-toolchain", "stable"),
        ("src/main.rs", ""),
        ("moved/in/rust-toolchain.toml", ""),
    ]);
    let found = repo.scan();
    let is_touched_by = |path: &str| found.is_touched_by(&repo.root.join(path));
    assert!(is_touched_by("a/rust-toolchain"));
    assert!(is_touched_by("new/.cargo/config.toml"));
    assert!(is_touched_by("moved"));
    assert!(!is_touched_by("src/main.rs"));
    assert!(!is_touched_by("src"));
    fs::remove_dir_all(repo.root.join("a")).unwrap();
    assert!(is_touched_by("a"));
}

#[test]
fn a_folder_that_isnt_there_is_an_error() {
    let repo = repo(&[]);
    assert!(scan(&repo.root, &repo.root.join("gone")).is_err());
}

#[test]
fn a_folder_inside_a_repo_also_counts_the_folders_above_it() {
    let repo = repo(&[
        (".cargo/config.toml", ""),
        ("crates/rust-toolchain", ""),
        ("crates/app/rust-toolchain", ""),
        ("other/rust-toolchain", ""),
    ]);
    let found = scan(&repo.root, &repo.root.join("crates/app")).unwrap();
    let paths: Vec<String> = found.files.into_keys().collect();
    let expected = [
        ".cargo/config.toml",
        "crates/app/rust-toolchain",
        "crates/rust-toolchain",
    ];
    assert_eq!(paths, expected);
}
