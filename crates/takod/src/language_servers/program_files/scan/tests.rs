use std::os::unix::fs::{PermissionsExt, symlink};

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
        scan(&self.root, &self.root, &[]).unwrap()
    }

    fn needs_repo_code(&self) -> Option<OffReason> {
        self.scan().needs_repo_code(&[]).map(|need| need.reason)
    }

    fn paths(&self) -> Vec<String> {
        self.scan().files.into_keys().collect()
    }

    fn problem(&self, path: &str) -> Problem {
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
        ("d/.rust-project.json", "{}"),
        ("d/rust-project.json", "{}"),
        ("target/rust-analyzer.toml", ""),
        ("src/main.rs", ""),
        ("config.toml", ""),
    ]);
    let expected = [
        ".cargo/config.toml",
        "a/.cargo/config",
        "a/b/rust-toolchain.toml",
        "c/rust-toolchain",
        "d/.rust-project.json",
        "d/rust-project.json",
        "target/rust-analyzer.toml",
    ];
    assert_eq!(repo.paths(), expected);
    assert_eq!(repo.needs_repo_code(), Some(OffReason::RustAnalyzerToml));
}

#[test]
fn a_problem_names_the_repo_or_the_folder_and_its_hash_stays_the_same() {
    for (problem, in_a_repo, in_a_folder) in [
        (
            Problem::Outside,
            "This file is outside the repo.",
            "This file is outside the folder.",
        ),
        (
            Problem::TooMany,
            "The repo has too many program files, or they hold too much text.",
            "The folder has too many program files, or they hold too much text.",
        ),
        (NOT_TEXT.into(), NOT_TEXT, NOT_TEXT),
    ] {
        assert_eq!(problem.text(RepoOrFolder::Repo), in_a_repo);
        assert_eq!(problem.text(RepoOrFolder::Folder), in_a_folder);
        let known_hash = bytes_hash(format!("problem: {in_a_repo}").as_bytes());
        assert_eq!(Content::Problem(problem).hash(), known_hash);
    }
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
        assert_eq!(problem, Some(Content::problem(Problem::Outside)), "{shown}");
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
    assert_eq!(repo.problem("rust-toolchain"), Problem::Outside);
    assert_eq!(repo.problem("rust-analyzer.toml"), BROKEN_LINK.into());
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
    assert_eq!(repo.problem("other/rust-toolchain"), Problem::Outside);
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
    assert_eq!(
        repo.problem(".cargo/config.toml"),
        NOT_A_CARGO_CONFIG.into()
    );
    assert_eq!(repo.problem("rust-toolchain.toml"), TOO_BIG.into());
    assert_eq!(repo.problem("rust-toolchain"), NOT_TEXT.into());
}

#[test]
fn a_problem_stays_when_the_same_file_is_reached_twice() {
    let repo = repo(&[
        (".cargo/config.toml", "include = ['../rust-toolchain']"),
        ("rust-toolchain", "stable"),
    ]);
    assert_eq!(repo.problem("rust-toolchain"), NOT_A_CARGO_CONFIG.into());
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
            .any(|content| *content == Content::problem(Problem::TooMany))
    );
    let long = repo(&[]);
    for number in 0..4 {
        long.write(&format!("{number}/rust-toolchain"), &"\n".repeat(60_000));
    }
    let files = long.scan().files;
    assert!(
        files
            .values()
            .any(|content| *content == Content::problem(Problem::TooMany))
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
    assert!(scan(&repo.root, &repo.root.join("gone"), &[]).is_err());
}

#[test]
fn a_folder_inside_a_repo_also_counts_the_folders_above_it() {
    let repo = repo(&[
        (".cargo/config.toml", ""),
        ("crates/rust-toolchain", ""),
        ("crates/app/rust-toolchain", ""),
        ("other/rust-toolchain", ""),
    ]);
    let found = scan(&repo.root, &repo.root.join("crates/app"), &[]).unwrap();
    let paths: Vec<String> = found.files.into_keys().collect();
    let expected = [
        ".cargo/config.toml",
        "crates/app/rust-toolchain",
        "crates/rust-toolchain",
    ];
    assert_eq!(paths, expected);
}

#[test]
fn a_config_above_the_repo_counts_and_names_its_programs() {
    let repo = repo(&[
        ("../.cargo/config.toml", "[build]\nrustc = 'api/tools/run'"),
        ("../rust-toolchain", "stable"),
        ("../rust-analyzer.toml", ""),
        ("../rust-project.json", "{}"),
    ]);
    let above = [repo.outside.clone()];
    let found = scan(&repo.root, &repo.root, &above).unwrap();
    let config = repo.outside.join(".cargo/config.toml");
    let toolchain = repo.outside.join("rust-toolchain");
    let shown = [&config, &toolchain].map(|path| path.to_str().unwrap());
    assert_eq!(found.files.keys().collect::<Vec<_>>(), shown);
    let is_text = |content: &Content| matches!(content, Content::Text(_));
    assert!(found.files.values().all(is_text));
    let need = found.needs_repo_code(&[]).unwrap();
    assert_eq!(
        (need.reason, need.file.as_str()),
        (OffReason::RepoProgram, shown[0])
    );
    assert_eq!(found.repo_programs(shown[0], &[])[0].name, "tools/run");
    assert!(found.is_touched_by(&config));
}

#[test]
fn a_file_that_a_config_above_the_repo_includes_keeps_the_server_off() {
    let repo = repo(&[
        ("../.cargo/config.toml", "include = ['more.toml']"),
        ("../.cargo/more.toml", ""),
    ]);
    let found = scan(&repo.root, &repo.root, std::slice::from_ref(&repo.outside)).unwrap();
    let included = repo.outside.join(".cargo/more.toml");
    let content = &found.files[included.to_str().unwrap()];
    assert_eq!(*content, Content::problem(Problem::Outside));
}

#[test]
fn a_program_from_the_repo_needs_the_repos_own_code() {
    let wrapper = "[build]\nrustc-wrapper = 'tools/run'";
    let project = r#"{ "sysroot": "../tools" }"#;
    let toolchain = "[toolchain]\npath = 'tools'";
    for (path, text) in [
        (".cargo/config.toml", wrapper),
        ("a/.cargo/config", wrapper),
        ("a/rust-toolchain.toml", toolchain),
        ("a/rust-toolchain", toolchain),
        ("a/rust-project.json", project),
    ] {
        let found = repo(&[(path, text)]);
        let expected = Some(OffReason::RepoProgram);
        assert_eq!(found.needs_repo_code(), expected, "{path}");
    }
}

#[test]
fn a_program_outside_the_repo_is_yours() {
    let repo = repo(&[
        (
            ".cargo/config.toml",
            "[build]\nrustc-wrapper = '../bin/run'\nrustc = 'my-rustc'",
        ),
        ("rust-toolchain.toml", "[toolchain]\npath = '/opt/rust'"),
    ]);
    assert_eq!(repo.needs_repo_code(), None);
    let other_folder = repo.outside.join("bin");
    assert_eq!(
        repo.scan().needs_repo_code(&[other_folder]),
        Some(NeedsRepoCode {
            reason: OffReason::RepoProgram,
            file: ".cargo/config.toml".to_string(),
        })
    );
}

#[test]
fn an_included_config_names_programs_from_two_folders_up() {
    let repo = repo(&[
        (".cargo/config.toml", "include = '../../bin/a/b.toml'"),
        ("a/.cargo/config.toml", "include = '../shared/one.toml'"),
        (
            "a/shared/one.toml",
            "[build]\nrustc-wrapper = '../../bin/run'",
        ),
    ]);
    assert_eq!(repo.needs_repo_code(), None);
    repo.write("a/shared/one.toml", "[build]\nrustc-wrapper = '../bin/run'");
    assert_eq!(repo.needs_repo_code(), Some(OffReason::RepoProgram));
}

#[test]
fn an_include_from_a_linked_cargo_folder_is_found_like_cargo_does() {
    let repo = repo(&[
        ("a/b/settings/config.toml", "include = '../one.toml'"),
        ("one.toml", ""),
    ]);
    repo.link(".cargo", "a/b/settings");
    assert_eq!(repo.paths(), [".cargo/config.toml", "one.toml"]);
}

#[test]
fn a_path_in_a_new_setting_counts_once_its_a_program() {
    let repo = repo(&[(".cargo/config.toml", "[env]\nNEW = 'tools/run'")]);
    let found = repo.scan();
    assert_eq!(found.needs_repo_code(&[]), None);
    assert!(found.is_touched_by(&repo.root.join("tools/run")));
    repo.write("tools/run", "");
    assert_eq!(repo.needs_repo_code(), None);
    let may_run = fs::Permissions::from_mode(0o755);
    fs::set_permissions(repo.root.join("tools/run"), may_run).unwrap();
    assert_eq!(repo.needs_repo_code(), Some(OffReason::RepoProgram));
}

#[test]
fn each_file_lists_the_programs_from_the_repo_it_names() {
    let config = "[build]\nrustc = '/opt/rustc'\nrustc-wrapper = 'tools/../tools/run'\nrustflags = '-Clinker=tools/ld'";
    let repo = repo(&[
        ("native/.cargo/config.toml", config),
        (
            "native/rust-toolchain.toml",
            "[toolchain]\nchannel = '1.92.0'",
        ),
    ]);
    let found = repo.scan();
    let program = |name: &str, is_known| RepoProgram {
        name: name.to_string(),
        is_known,
    };
    assert_eq!(
        found.repo_programs("native/.cargo/config.toml", &[]),
        [
            program("native/tools/run", true),
            program("tools/ld", false)
        ]
    );
    assert_eq!(found.repo_programs("native/rust-toolchain.toml", &[]), []);
}

#[test]
fn a_toolchain_or_project_file_tako_cant_read_is_a_problem() {
    let repo = repo(&[
        ("rust-toolchain.toml", "[toolchain\nchannel = 1"),
        ("rust-project.json", "{"),
    ]);
    assert_eq!(repo.problem("rust-toolchain.toml"), NOT_TOML.into());
    assert_eq!(repo.problem("rust-project.json"), NOT_JSON.into());
}
