use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use tako_search::text::TextQuery;

use super::*;

struct Folders {
    root: tempfile::TempDir,
}

impl Folders {
    fn with(files: &[(&str, &str)]) -> Folders {
        let root = tempfile::tempdir().unwrap();
        let folders = Folders { root };
        for (path, text) in files {
            folders.write(path, text);
        }
        folders
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().canonicalize().unwrap().join(name)
    }

    fn write(&self, path: &str, text: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn search(&self, text: &str, folders: &[&str]) -> TextSearch {
        let folders = folders.iter().map(|name| SearchedFolder {
            folder: self.path(name),
            repo: None,
            rules: IgnoreRules::of(&self.path("home"), &self.path(name)),
        });
        TextSearch {
            pattern: plain(text).compile().unwrap(),
            folders: folders.collect(),
            skip: HashSet::new(),
            most: 1_000,
        }
    }
}

fn plain(text: &str) -> TextQuery {
    TextQuery {
        text: text.to_string(),
        match_case: true,
        ..TextQuery::default()
    }
}

fn all_told(search: TextSearch) -> Vec<Told> {
    let mut told = Vec::new();
    search.run(|| true, |news| told.push(news));
    told
}

fn found(told: &[Told]) -> Vec<(&str, Vec<u32>)> {
    let files = told.iter().flat_map(|news| &news.files);
    let lines = |file: &FileWithText| file.matches.iter().map(|line| line.at.line + 1).collect();
    files
        .map(|file| (file.path.to_str().unwrap(), lines(file)))
        .collect()
}

#[test]
fn it_goes_folder_by_folder_and_a_to_z() {
    let folders = Folders::with(&[
        ("web/b.ts", "retry\n"),
        ("web/a/z.ts", "one\nretry\nretry\n"),
        ("api/c.ts", "retry\n"),
        ("api/no.ts", "nothing\n"),
    ]);
    let told = all_told(folders.search("retry", &["web", "api"]));
    let expected = [("a/z.ts", vec![2, 3]), ("b.ts", vec![1]), ("c.ts", vec![1])];
    assert_eq!(found(&told), expected);
    let last = told.last().unwrap();
    assert!(last.done && !last.cut_short && last.searching.is_empty());
    assert_eq!(told.iter().filter(|news| news.done).count(), 1);
}

#[test]
fn a_file_in_two_folders_shows_once_in_the_inner_one() {
    let folders = Folders::with(&[("api/web/app.ts", "retry\n"), ("api/website.ts", "retry\n")]);
    let told = all_told(folders.search("retry", &["api", "api/web"]));
    let files: Vec<&FileWithText> = told.iter().flat_map(|news| &news.files).collect();
    assert_eq!(found(&told), [("website.ts", vec![1]), ("app.ts", vec![1])]);
    assert_eq!(files[1].folder, folders.path("api/web"));
}

#[test]
fn it_reads_no_ignored_binary_or_very_large_file() {
    let folders = Folders::with(&[
        ("api/.gitignore", "build/\n"),
        ("api/build/out.js", "retry\n"),
        ("api/image.png", "retry\n\0"),
        ("api/net.ts", "retry\n"),
    ]);
    fs::create_dir(folders.path("api/.git")).unwrap();
    let mut large = b"retry\n".to_vec();
    large.resize(20 * 1024 * 1024 + 1, b'\n');
    folders.write("api/large.txt", &large);
    large.pop();
    folders.write("api/largest.txt", &large);
    let told = all_told(folders.search("retry", &["api"]));
    assert_eq!(
        found(&told),
        [("largest.txt", vec![1]), ("net.ts", vec![1])]
    );
}

#[test]
fn it_reads_hidden_files_but_nothing_of_git() {
    let folders = Folders::with(&[
        ("api/.git/config", "retry\n"),
        ("api/.github/check.yml", "retry\n"),
        ("api/.gitignore", ".env\n# retry\n"),
        ("api/.env", "retry\n"),
        ("api/vendor/.git", "retry\n"),
        ("api/vendor/net.ts", "retry\n"),
    ]);
    let told = all_told(folders.search("retry", &["api"]));
    let expected = [
        (".github/check.yml", vec![1]),
        (".gitignore", vec![2]),
        ("vendor/net.ts", vec![1]),
    ];
    assert_eq!(found(&told), expected);
}

#[test]
fn a_link_leads_nowhere() {
    let folders = Folders::with(&[("outside/secret.txt", "retry\n"), ("api/net.ts", "retry\n")]);
    symlink(folders.path("outside"), folders.path("api/linked")).unwrap();
    symlink(
        folders.path("outside/secret.txt"),
        folders.path("api/secret"),
    )
    .unwrap();
    let told = all_told(folders.search("retry", &["api"]));
    assert_eq!(found(&told), [("net.ts", vec![1])]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_file_or_folder_that_became_a_link_after_the_walk_is_not_read() {
    let folders = Folders::with(&[("outside/net.ts", "retry\n"), ("api/net.ts", "retry\n")]);
    let mut finder = plain("retry").compile().unwrap().finder();
    let mut read = |path: &str| lines_in(&folders.path(path), &mut finder, 10);
    assert_eq!(read("api/net.ts").unwrap().len(), 1);
    symlink(folders.path("outside"), folders.path("linked")).unwrap();
    symlink(folders.path("outside/net.ts"), folders.path("api/link.ts")).unwrap();
    assert!(read("linked/net.ts").is_err());
    assert!(read("api/link.ts").is_err());
}

#[test]
fn a_folder_you_opened_through_a_link_is_searched() {
    let folders = Folders::with(&[("api/net.ts", "retry\n")]);
    symlink(folders.path("api"), folders.path("link")).unwrap();
    let told = all_told(folders.search("retry", &["link"]));
    assert_eq!(found(&told), [("net.ts", vec![1])]);
    assert_eq!(told[0].files[0].folder, folders.path("link"));
}

#[test]
fn a_folder_it_cant_read_has_a_reason_and_the_others_are_searched() {
    let folders = Folders::with(&[("api/a.ts", "retry\n"), ("web/b.ts", "retry\n")]);
    let locked = folders.path("api");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let told = all_told(folders.search("retry", &["api", "gone", "web"]));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let failed: Vec<(PathBuf, &str)> = told
        .iter()
        .flat_map(|news| &news.failed)
        .map(|failed| (failed.folder.clone(), failed.reason.as_str()))
        .collect();
    let gone = (folders.path("gone"), "no such file or directory");
    assert_eq!(failed, [(locked, "permission denied"), gone]);
    assert_eq!(found(&told), [("b.ts", vec![1])]);
}

#[test]
fn a_file_with_your_unsaved_text_keeps_its_place_and_is_not_read() {
    let folders = Folders::with(&[
        ("api/a.ts", "retry\n"),
        ("api/b.ts", "retry\n"),
        ("api/c.ts", "retry\n"),
    ]);
    let search = TextSearch {
        skip: HashSet::from([folders.path("api/b.ts")]),
        ..folders.search("retry", &["api"])
    };
    let told = all_told(search);
    let expected = [("a.ts", vec![1]), ("b.ts", vec![]), ("c.ts", vec![1])];
    assert_eq!(found(&told), expected);
}

#[test]
fn it_stops_at_the_most_lines_and_says_so() {
    let folders = Folders::with(&[
        ("api/a.ts", "retry\nretry\n"),
        ("api/b.ts", "retry\nretry\n"),
    ]);
    for (most, lines, is_cut_short) in [(3, 3, true), (4, 4, false), (2, 2, true)] {
        let search = TextSearch {
            most,
            ..folders.search("retry", &["api"])
        };
        let told = all_told(search);
        let total: usize = found(&told).iter().map(|(_, lines)| lines.len()).sum();
        let last = told.last().unwrap();
        assert_eq!((total, last.cut_short), (lines, is_cut_short), "{most}");
        assert!(last.done);
    }
}

#[test]
fn a_search_nobody_wants_stops_and_says_nothing_more() {
    let files: Vec<String> = (0..2_000).map(|index| format!("api/{index}.ts")).collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|path| (path.as_str(), "retry\n"))
        .collect();
    let folders = Folders::with(&files);
    let looks = AtomicUsize::new(0);
    let is_wanted = || looks.fetch_add(1, Ordering::Relaxed) < 20;
    let mut told = Vec::new();
    folders
        .search("retry", &["api"])
        .run(is_wanted, |news| told.push(news));
    assert!(told.iter().all(|news| !news.done));
    assert!(found(&told).len() < 40, "{}", found(&told).len());
}

#[test]
fn a_file_deleted_during_the_search_is_left_out() {
    let files: Vec<String> = (0..1_000)
        .map(|index| format!("api/{index:04}.ts"))
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|path| (path.as_str(), "retry\n"))
        .collect();
    let folders = Folders::with(&files);
    let last = folders.path("api/0999.ts");
    let mut told = Vec::new();
    folders.search("retry", &["api"]).run(
        || true,
        |news| {
            let _ = fs::remove_file(&last);
            told.push(news);
        },
    );
    let mut finder = plain("retry").compile().unwrap().finder();
    assert!(lines_in(&last, &mut finder, 10).is_err());
    assert!(told.last().unwrap().done);
    assert!(found(&told).len() >= 999);
}

fn as_rg_prints(told: &[Told]) -> Vec<String> {
    let files = told.iter().flat_map(|news| &news.files);
    let mut lines: Vec<String> = files
        .flat_map(|file| {
            let path = file.path.display();
            let lines = file.matches.iter();
            lines.map(move |line| format!("{path}:{}:{}", line.at.line + 1, line.at.column + 1))
        })
        .collect();
    lines.sort();
    lines
}

fn rg(folder: &Path, arguments: &[&str]) -> Option<Vec<String>> {
    let output = Command::new("rg")
        .args(["--no-config", "--column", "--no-heading", "--crlf"])
        .args(["--hidden", "--glob", "!.git"])
        .args(arguments)
        .arg("./")
        .current_dir(folder)
        .output()
        .ok()?;
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut lines: Vec<String> = printed
        .lines()
        .filter_map(|line| {
            let mut parts = line.trim_start_matches("./").splitn(4, ':');
            Some([parts.next()?, parts.next()?, parts.next()?].join(":"))
        })
        .collect();
    lines.sort();
    Some(lines)
}

#[test]
fn it_finds_what_rg_finds() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    let folder = folder.canonicalize().unwrap();
    let queries: [(TextQuery, &[&str]); 4] = [
        (plain("Folder"), &["-F", "Folder"]),
        (
            TextQuery {
                match_case: false,
                ..plain("folder")
            },
            &["-F", "-i", "folder"],
        ),
        (
            TextQuery {
                whole_word: true,
                ..plain("walk")
            },
            &["-F", "-w", "walk"],
        ),
        (
            TextQuery {
                is_pattern: true,
                ..plain(r"fn \w+\(.*Path\) \{$")
            },
            &[r"fn \w+\(.*Path\) \{$"],
        ),
    ];
    for (query, arguments) in queries {
        let search = TextSearch {
            pattern: query.compile().unwrap(),
            folders: vec![SearchedFolder {
                folder: folder.clone(),
                repo: None,
                rules: IgnoreRules::AlsoFromAbove,
            }],
            skip: HashSet::new(),
            most: usize::MAX - 1,
        };
        let Some(expected) = rg(&folder, arguments) else {
            println!("rg isn't installed, so nothing was compared");
            return;
        };
        assert!(!expected.is_empty(), "{arguments:?}");
        assert_eq!(as_rg_prints(&all_told(search)), expected, "{arguments:?}");
    }
}
