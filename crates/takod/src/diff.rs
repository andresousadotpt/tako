pub(crate) mod cache;
mod patch;
mod words;

use imara_diff::{Algorithm, Diff, InternedInput};
use tako_protocol::diff::ChangedWords;

const WHOLE_FILE_BYTES: usize = 256 * 1024;
const LINES_AROUND_A_CHANGE: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version<'a> {
    pub path: &'a str,
    pub mode: &'a str,
    pub text: &'a str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparison {
    pub patch: String,
    pub words: Vec<ChangedWords>,
}

pub fn compare(old: Option<Version>, new: Option<Version>) -> Comparison {
    let text_of = |version: Option<Version<'_>>| version.map_or(0, |version| version.text.len());
    let context = if text_of(old).max(text_of(new)) < WHOLE_FILE_BYTES {
        usize::MAX
    } else {
        LINES_AROUND_A_CHANGE
    };
    let old_lines = lines_of(old);
    let new_lines = lines_of(new);
    let mut input: InternedInput<&str> = InternedInput::default();
    input.update_before(old_lines.iter().copied());
    input.update_after(new_lines.iter().copied());
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    let blocks: Vec<patch::Block> = diff
        .hunks()
        .map(|hunk| patch::Block {
            old: hunk.before.start as usize..hunk.before.end as usize,
            new: hunk.after.start as usize..hunk.after.end as usize,
        })
        .collect();
    let mut patch = patch::headers(old, new, !blocks.is_empty());
    patch::push_hunks(&mut patch, &old_lines, &new_lines, &blocks, context);
    Comparison {
        patch,
        words: blocks
            .iter()
            .flat_map(|block| words::changed(&old_lines, &new_lines, block))
            .collect(),
    }
}

fn lines_of(version: Option<Version<'_>>) -> Vec<&str> {
    let text = version.map_or("", |version| version.text);
    text.split_inclusive('\n').collect()
}

#[cfg(test)]
mod tests {
    use tako_protocol::task::DiffSide;

    use super::*;

    const MODE: &str = "100644";

    fn version<'a>(path: &'a str, text: &'a str) -> Option<Version<'a>> {
        Some(Version {
            path,
            mode: MODE,
            text,
        })
    }

    fn words_of<'a>(comparison: &Comparison, old: &'a str, new: &'a str) -> Vec<(char, &'a str)> {
        comparison
            .words
            .iter()
            .map(|words| {
                let (mark, text) = match words.side {
                    DiffSide::Old => ('-', old),
                    DiffSide::New => ('+', new),
                };
                let line = text.lines().nth(words.line as usize - 1).unwrap();
                (mark, &line[words.start as usize..words.end as usize])
            })
            .collect()
    }

    #[test]
    fn a_changed_line_shows_in_the_whole_file_with_its_words() {
        let old = "fn main() {\n    let retries = 1;\n    send(retries);\n}\n";
        let new = "fn main() {\n    let retries = 3;\n    send(retries);\n}\n";
        let comparison = compare(version("main.rs", old), version("main.rs", new));
        assert_eq!(
            comparison.patch,
            "diff --git a/main.rs b/main.rs\n--- a/main.rs\n+++ b/main.rs\n@@ -1,4 +1,4 @@\n fn main() {\n-    let retries = 1;\n+    let retries = 3;\n     send(retries);\n }\n"
        );
        assert_eq!(words_of(&comparison, old, new), [('-', "1"), ('+', "3")]);
    }

    #[test]
    fn an_added_file_has_one_side_and_no_words() {
        let comparison = compare(None, version("new.txt", "one\ntwo\n"));
        assert_eq!(
            comparison.patch,
            "diff --git a/new.txt b/new.txt\nnew file mode 100644\n--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+one\n+two\n"
        );
        assert!(comparison.words.is_empty());
    }

    #[test]
    fn a_deleted_file_has_one_side() {
        let comparison = compare(version("old.txt", "one\n"), None);
        assert_eq!(
            comparison.patch,
            "diff --git a/old.txt b/old.txt\ndeleted file mode 100644\n--- a/old.txt\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-one\n"
        );
    }

    #[test]
    fn a_renamed_file_has_both_names() {
        let comparison = compare(version("a.txt", "one\n"), version("b c.txt", "one\n"));
        assert_eq!(
            comparison.patch,
            "diff --git a/a.txt b/b c.txt\nrename from a.txt\nrename to b c.txt\n"
        );
    }

    #[test]
    fn a_new_mode_shows_without_text() {
        let runnable = Version {
            path: "run.sh",
            mode: "100755",
            text: "ls\n",
        };
        assert_eq!(
            compare(version("run.sh", "ls\n"), Some(runnable)).patch,
            "diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n"
        );
    }

    #[test]
    fn a_missing_last_newline_is_marked_on_its_side() {
        let comparison = compare(version("a", "one\ntwo"), version("a", "one\ntwo\n"));
        assert!(
            comparison
                .patch
                .ends_with(" one\n-two\n\\ No newline at end of file\n+two\n")
        );
        assert!(comparison.words.is_empty());
    }

    #[test]
    fn crlf_lines_keep_their_carriage_return() {
        let comparison = compare(
            version("a", "one\r\ntwo\r\n"),
            version("a", "one\r\nthree\r\n"),
        );
        assert!(
            comparison
                .patch
                .ends_with("@@ -1,2 +1,2 @@\n one\r\n-two\r\n+three\r\n")
        );
    }

    #[test]
    fn words_never_split_a_character() {
        let old = "let name = \"café 👩‍💻 日本\";\n";
        let new = "let name = \"cafe\u{301} 👩‍🚀 日本\";\n";
        let comparison = compare(version("a", old), version("a", new));
        assert_eq!(
            words_of(&comparison, old, new),
            [
                ('-', "café"),
                ('-', "👩‍💻"),
                ('+', "cafe\u{301}"),
                ('+', "👩‍🚀")
            ]
        );
    }

    #[test]
    fn a_big_file_shows_only_the_lines_around_a_change() {
        let lines: Vec<String> = (1..=40_000).map(|n| format!("line {n}\n")).collect();
        let old = lines.concat();
        let mut changed = lines.clone();
        changed[99] = "changed\n".to_string();
        changed[105] = "changed too\n".to_string();
        changed[29_999] = "changed\n".to_string();
        let new = changed.concat();
        let patch = compare(version("a", &old), version("a", &new)).patch;
        let hunks: Vec<&str> = patch
            .lines()
            .filter(|line| line.starts_with("@@"))
            .collect();
        assert_eq!(hunks, ["@@ -97,13 +97,13 @@", "@@ -29997,7 +29997,7 @@"]);
    }
}
