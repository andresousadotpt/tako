use std::path::{Component, Path, PathBuf};

use tako_protocol::task::{Found, Intent, Stakes};

const BUILDING: [&str; 8] = [
    "add",
    "build",
    "create",
    "implement",
    "introduce",
    "make",
    "support",
    "write",
];
const URGENT: [&str; 4] = ["hotfix", "urgent", "asap", "just ship it"];
const LEARNING: [&str; 5] = [
    "teach me",
    "learn",
    "help me understand",
    "quiz me",
    "practice",
];
const DEBUG: [&str; 27] = [
    "error",
    "errors",
    "bug",
    "bugs",
    "debug",
    "crash",
    "crashes",
    "crashed",
    "fails",
    "failing",
    "failed",
    "broken",
    "panic",
    "panics",
    "exception",
    "exceptions",
    "flaky",
    "hangs",
    "stuck",
    "segfault",
    "leak",
    "leaks",
    "regression",
    "doesn't work",
    "not working",
    "stopped working",
    "wrong result",
];
const REFACTOR: [&str; 9] = [
    "refactor",
    "rename",
    "clean up",
    "cleanup",
    "simplify",
    "extract",
    "restructure",
    "deduplicate",
    "split up",
];
const EXPLORE: [&str; 6] = [
    "explore",
    "show me around",
    "new codebase",
    "new to this codebase",
    "new in this repo",
    "map of the codebase",
];
const RESEARCH: [&str; 9] = [
    "why", "how do", "how does", "how is", "what is", "what are", "research", "compare", "explain",
];
const STACK_TRACES: [&str; 6] = [
    "traceback (most recent call last)",
    "stack backtrace:",
    "\n    at ",
    "\n\tat ",
    "panicked at ",
    "goroutine 1 [",
];
const HIGH_STAKES: [&str; 35] = [
    "auth",
    "oauth",
    "authentication",
    "authorization",
    "authenticate",
    "authorize",
    "login",
    "signin",
    "password",
    "passwords",
    "credentials",
    "session token",
    "payment",
    "payments",
    "billing",
    "checkout",
    "invoice",
    "invoices",
    "refund",
    "refunds",
    "migration",
    "migrations",
    "migrate",
    "concurrency",
    "concurrent",
    "race condition",
    "deadlock",
    "mutex",
    "thread safe",
    "drop table",
    "delete data",
    "deletes data",
    "deleting data",
    "purge",
    "truncate",
];
const DOC_ENDINGS: [&str; 5] = ["md", "mdx", "rst", "txt", "adoc"];

pub struct Reading {
    pub found: Found,
    pub names_only_docs: bool,
}

pub struct Sources<'a> {
    pub folders: &'a [PathBuf],
    pub open_file: Option<&'a Path>,
    pub your_high_stakes: &'a [String],
}

pub fn read(prompt: &str, sources: &Sources) -> Reading {
    let words = Words::of(prompt);
    let named = paths_in(prompt, sources.folders);
    let in_a_repo = sources.open_file.filter(|path| path.is_relative());
    let open = in_a_repo.map(|path| path.display().to_string());
    let paths = if named.is_empty() {
        open.into_iter().collect()
    } else {
        named.clone()
    };
    let is_high = words.has_any(&HIGH_STAKES)
        || paths
            .iter()
            .any(|path| is_high_stakes(path, sources.your_high_stakes));
    Reading {
        found: Found {
            intent: intent(prompt, &words),
            area: paths.first().map(|path| area_of(path)),
            known: false,
            stakes: if is_high { Stakes::High } else { Stakes::Low },
        },
        names_only_docs: !named.is_empty() && named.iter().all(|path| is_a_doc(path)),
    }
}

pub fn is_high_stakes(path: &str, yours: &[String]) -> bool {
    Words::of_path(path).has_any(&HIGH_STAKES)
        || yours.iter().any(|own| Path::new(path).starts_with(own))
}

fn intent(prompt: &str, words: &Words) -> Intent {
    let lower = prompt.to_lowercase();
    if words.has_any(&URGENT) {
        Intent::Urgent
    } else if STACK_TRACES.iter().any(|trace| lower.contains(trace)) {
        Intent::Debug
    } else if words.has_any(&LEARNING) {
        Intent::Learning
    } else if words.start_with_any(&BUILDING) {
        Intent::Feature
    } else if words.has_any(&REFACTOR) {
        Intent::Refactor
    } else if words.has_any(&EXPLORE) {
        Intent::Explore
    } else if words.has_any(&DEBUG) {
        Intent::Debug
    } else if words.has_any(&RESEARCH) {
        Intent::Research
    } else {
        Intent::Feature
    }
}

struct Words(String);

impl Words {
    fn of(text: &str) -> Words {
        let kept = |letter: char| {
            if letter.is_alphanumeric() || letter == '\'' {
                letter.to_lowercase().next().unwrap_or(letter)
            } else {
                ' '
            }
        };
        let spaced: String = text.replace('’', "'").chars().map(kept).collect();
        let words: Vec<&str> = spaced.split_whitespace().collect();
        Words(format!(" {} ", words.join(" ")))
    }

    fn of_path(path: &str) -> Words {
        let mut spaced = String::new();
        let mut before = ' ';
        for letter in path.chars() {
            if before.is_lowercase() && letter.is_uppercase() {
                spaced.push(' ');
            }
            spaced.push(letter);
            before = letter;
        }
        Words::of(&spaced)
    }

    fn has_any(&self, wanted: &[&str]) -> bool {
        wanted
            .iter()
            .any(|own| self.0.contains(&format!(" {own} ")))
    }

    fn start_with_any(&self, wanted: &[&str]) -> bool {
        wanted
            .iter()
            .any(|own| self.0.starts_with(&format!(" {own} ")))
    }
}

pub fn files_named_in(prompt: &str, folder: &Path) -> Vec<String> {
    let mut paths = paths_in(prompt, &[folder.to_path_buf()]);
    paths.retain(|path| folder.join(path).is_file());
    paths
}

fn paths_in(prompt: &str, folders: &[PathBuf]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for word in prompt.split_whitespace() {
        let path = without_marks(word);
        if is_in_a_folder(path, folders) && !paths.iter().any(|known| known == path) {
            paths.push(path.to_string());
        }
    }
    paths
}

fn without_marks(word: &str) -> &str {
    let is_mark = |letter: char| !letter.is_alphanumeric() && !"._-/@".contains(letter);
    let bare = word.trim_matches(is_mark).trim_end_matches('.');
    let bare = bare.strip_prefix("./").unwrap_or(bare);
    match bare.split_once(':') {
        Some((path, line)) if line.starts_with(|first: char| first.is_ascii_digit()) => path,
        _ => bare,
    }
}

fn is_in_a_folder(path: &str, folders: &[PathBuf]) -> bool {
    let named = Path::new(path);
    let stays_inside = named
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let looks_like_one = path.contains('/') || named.extension().is_some();
    stays_inside && looks_like_one && folders.iter().any(|folder| folder.join(named).exists())
}

fn area_of(path: &str) -> String {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some((_, last)) if path.ends_with('/') || !last.contains('.') => {
            format!("{}/", path.trim_end_matches('/'))
        }
        Some((folder, _)) => format!("{folder}/"),
        None => path.to_string(),
    }
}

fn is_a_doc(path: &str) -> bool {
    let ending = Path::new(path)
        .extension()
        .and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| DOC_ENDINGS.contains(&ending.to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn read_in_repo(prompt: &str) -> Reading {
        read_with(prompt, None)
    }

    fn read_with(prompt: &str, open_file: Option<&str>) -> Reading {
        let repo = tempfile::tempdir().unwrap();
        for file in [
            "README.md",
            "docs/setup.md",
            "src/sync/client.ts",
            "src/userAuth/form.ts",
            "src/author/page.ts",
            "ledger/total.rs",
        ] {
            let path = repo.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        read(
            prompt,
            &Sources {
                folders: &[repo.path().to_path_buf()],
                open_file: open_file.map(Path::new),
                your_high_stakes: &["ledger".to_string()],
            },
        )
    }

    #[test]
    fn each_prompt_gets_its_intent() {
        for (prompt, intent) in [
            ("Dark mode for the settings page", Intent::Feature),
            ("Fix a typo in README.md", Intent::Feature),
            ("Add an error message to the form", Intent::Feature),
            (
                "Add retry to the sync client. Don't send a write twice.",
                Intent::Feature,
            ),
            ("The login page shows an error", Intent::Debug),
            ("The upload doesn’t work", Intent::Debug),
            (
                "Look:\nTraceback (most recent call last)\n  File x",
                Intent::Debug,
            ),
            ("Rename the users table", Intent::Refactor),
            ("Why is the cache cold?", Intent::Research),
            ("How does the retry work", Intent::Research),
            ("Teach me how B-trees work", Intent::Learning),
            ("Explore this repo, I'm new here", Intent::Explore),
            ("Hotfix: the login fails", Intent::Urgent),
            ("The terror of whyever", Intent::Feature),
        ] {
            assert_eq!(read_in_repo(prompt).found.intent, intent, "{prompt}");
        }
    }

    #[test]
    fn the_area_is_the_folder_of_the_first_path_that_is_there() {
        for (prompt, area) in [
            ("Retry in src/sync/client.ts, please", Some("src/sync/")),
            ("Look at `src/sync/client.ts:42`.", Some("src/sync/")),
            ("Clean up src/sync", Some("src/sync/")),
            ("Fix a typo in README.md.", Some("README.md")),
            ("Use retry and/or backoff in src/none.ts", None),
            ("Read /etc/hosts and ../README.md", None),
            ("Dark mode", None),
        ] {
            assert_eq!(read_in_repo(prompt).found.area.as_deref(), area, "{prompt}");
        }
    }

    #[test]
    fn the_open_file_gives_the_area_when_the_prompt_names_none() {
        let open = Some("src/userAuth/form.ts");
        let found = read_with("Make it faster", open).found;
        assert_eq!(found.area.as_deref(), Some("src/userAuth/"));
        assert_eq!(found.stakes, Stakes::High);
        let outside = read_with("Make it faster", Some("/Users/example/auth/form.ts")).found;
        assert_eq!((outside.area, outside.stakes), (None, Stakes::Low));
        let named = read_with("Make src/sync faster", open).found;
        assert_eq!(named.area.as_deref(), Some("src/sync/"));
        assert_eq!(named.stakes, Stakes::Low);
    }

    #[test]
    fn the_prompt_or_its_paths_make_the_stakes_high() {
        for (prompt, stakes) in [
            ("Change how payments are sent", Stakes::High),
            ("Fix the race condition in the queue", Stakes::High),
            ("Tidy src/userAuth/form.ts", Stakes::High),
            ("Round the total in ledger/total.rs", Stakes::High),
            ("Show the bio in src/author/page.ts", Stakes::Low),
            ("Add retry to src/sync/client.ts", Stakes::Low),
        ] {
            assert_eq!(read_in_repo(prompt).found.stakes, stakes, "{prompt}");
        }
    }

    #[test]
    fn only_docs_means_every_path_is_a_doc() {
        for (prompt, only_docs) in [
            ("Fix a typo in README.md", true),
            ("Move README.md to docs/setup.md", true),
            ("Say in README.md what src/sync/client.ts does", false),
            ("Fix a typo", false),
        ] {
            assert_eq!(read_in_repo(prompt).names_only_docs, only_docs, "{prompt}");
        }
    }
}
