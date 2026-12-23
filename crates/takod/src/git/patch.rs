#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddedLines {
    pub commit: Option<String>,
    pub path: String,
    pub first_line: u32,
    pub text: String,
}

#[derive(Default)]
struct Reader {
    commit: Option<String>,
    path: String,
    line: u32,
    signs: Option<usize>,
    found: Vec<AddedLines>,
}

pub fn added_lines(printed: &[u8]) -> Vec<AddedLines> {
    let mut reader = Reader::default();
    for line in String::from_utf8_lossy(printed).split('\n') {
        reader.read(line);
    }
    reader.found
}

impl Reader {
    fn read(&mut self, line: &str) {
        if let Some((signs, first_line)) = hunk(line) {
            self.signs = Some(signs);
            self.line = first_line;
        } else if let Some(signs) = self.signs
            && line.starts_with(['+', '-', ' ', '\\'])
        {
            self.read_in_a_hunk(line, signs);
        } else {
            self.signs = None;
            self.read_header(line);
        }
    }

    fn read_header(&mut self, line: &str) {
        if let Some(path) = line.strip_prefix("+++ ") {
            self.path = new_path(path);
        } else if is_commit(line) {
            self.commit = Some(line.to_string());
        }
    }

    fn read_in_a_hunk(&mut self, line: &str, signs: usize) {
        let Some((marks, text)) = line.split_at_checked(signs) else {
            return;
        };
        if marks.contains(['-', '\\']) {
            return;
        }
        if marks.contains('+') {
            self.add(text);
        }
        self.line += 1;
    }

    fn add(&mut self, text: &str) {
        let line = self.line;
        if let Some(last) = self.found.last_mut()
            && last.path == self.path
            && last.commit == self.commit
            && last.next_line() == line
        {
            last.text.push_str(text);
            last.text.push('\n');
            return;
        }
        self.found.push(AddedLines {
            commit: self.commit.clone(),
            path: self.path.clone(),
            first_line: line,
            text: format!("{text}\n"),
        });
    }
}

impl AddedLines {
    fn next_line(&self) -> u32 {
        let count = self.text.matches('\n').count();
        self.first_line + u32::try_from(count).unwrap_or(u32::MAX)
    }
}

fn hunk(line: &str) -> Option<(usize, u32)> {
    let ats = line.bytes().take_while(|byte| *byte == b'@').count();
    if ats < 2 {
        return None;
    }
    let new = line
        .split(' ')
        .take(ats + 1)
        .find_map(|part| part.strip_prefix('+'))?;
    let first_line = new.split(',').next()?.parse().ok()?;
    Some((ats - 1, first_line))
}

fn new_path(printed: &str) -> String {
    let printed = printed.trim_end_matches('\t');
    let unquoted = printed
        .strip_prefix('"')
        .and_then(|path| path.strip_suffix('"'))
        .unwrap_or(printed);
    unquoted.strip_prefix("b/").unwrap_or(unquoted).to_string()
}

fn is_commit(line: &str) -> bool {
    matches!(line.len(), 40 | 64) && line.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "d3280da95dbf7e73a9b8d424eacd4c868585fcf8";

    fn found(patch: &str) -> Vec<(String, u32, String)> {
        added_lines(patch.as_bytes())
            .into_iter()
            .map(|added| (added.path, added.first_line, added.text))
            .collect()
    }

    fn lines(path: &str, first: u32, text: &str) -> (String, u32, String) {
        (path.to_string(), first, text.to_string())
    }

    #[test]
    fn reads_each_run_of_added_lines_with_its_place() {
        let patch = "diff --git a/a.rs b/a.rs\nindex 1..2 100644\n--- a/a.rs\n+++ b/a.rs\n@@ -3 +3,2 @@ fn a() {\n-old\n+one\n+two\n@@ -9,0 +11 @@\n+three\n\\ No newline at end of file\ndiff --git a/b c.txt b/b c.txt\n--- /dev/null\n+++ b/b c.txt\t\n@@ -0,0 +1 @@\n+four\n";
        assert_eq!(
            found(patch),
            [
                lines("a.rs", 3, "one\ntwo\n"),
                lines("a.rs", 11, "three\n"),
                lines("b c.txt", 1, "four\n"),
            ]
        );
    }

    #[test]
    fn an_added_line_that_looks_like_a_header_is_text() {
        let patch = "+++ b/notes.md\n@@ -0,0 +1,3 @@\n+++ b/other.md\n+@@ -1 +1 @@\n+diff --git\n";
        assert_eq!(
            found(patch),
            [lines(
                "notes.md",
                1,
                "++ b/other.md\n@@ -1 +1 @@\ndiff --git\n"
            )]
        );
    }

    #[test]
    fn a_merge_gives_the_lines_it_adds() {
        let patch = format!(
            "{COMMIT}\ndiff --cc a.rs\nindex 1,2..3\n--- a/a.rs\n+++ b/a.rs\n@@@ -1,1 -1,1 +1,3 @@@\n- main\n -side\n++both\n +mine\n++merged\n"
        );
        let added = added_lines(patch.as_bytes());
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].commit.as_deref(), Some(COMMIT));
        assert_eq!(
            (added[0].first_line, added[0].text.as_str()),
            (1, "both\nmine\nmerged\n")
        );
    }
}
