use crate::exceptions::{ApprovedComment, Exceptions, FILE};
use crate::kind::Kind;

pub struct SourceFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

pub fn problems(files: &[SourceFile], exceptions: &Exceptions) -> Vec<String> {
    let mut unused_approvals: Vec<&ApprovedComment> = exceptions.comments.iter().collect();
    let mut problems = Vec::new();
    for file in files.iter().filter(|file| exceptions.says_ours(&file.path)) {
        match comments_with_lines(file) {
            Ok(comments) => problems.extend(
                comments
                    .into_iter()
                    .filter(|(_, text)| !use_approval(&mut unused_approvals, &file.path, text))
                    .map(|(line, text)| format!("{}:{line}: {text}", file.path)),
            ),
            Err(problem) => problems.push(format!("{}: {problem}", file.path)),
        }
    }
    problems.extend(unused_approvals.into_iter().map(comment_is_gone));
    problems.extend(missing_files(files, exceptions));
    problems
}

fn use_approval(unused: &mut Vec<&ApprovedComment>, path: &str, text: &str) -> bool {
    let approval = unused
        .iter()
        .position(|entry| entry.path == path && entry.text == text);
    approval.map(|index| unused.remove(index)).is_some()
}

fn comment_is_gone(entry: &ApprovedComment) -> String {
    let ApprovedComment { path, text, .. } = entry;
    format!("{FILE}: {path} has no comment \"{text}\". Remove its entry.")
}

fn missing_files(files: &[SourceFile], exceptions: &Exceptions) -> impl Iterator<Item = String> {
    exceptions
        .not_our_files
        .iter()
        .filter(|entry| files.iter().all(|file| file.path != entry.path))
        .map(|entry| format!("{FILE}: {} doesn't exist. Remove its entry.", entry.path))
}

fn comments_with_lines(file: &SourceFile) -> Result<Vec<(usize, String)>, String> {
    let kind = Kind::of(&file.path).ok_or(
        "the check doesn't know this kind of file. Add it to crates/code-comments/src/kind.rs",
    )?;
    if kind == Kind::NotCode {
        return Ok(Vec::new());
    }
    let source = str::from_utf8(&file.bytes).map_err(|_| "the file isn't UTF-8 text")?;
    let comments = kind.comments(source)?;
    Ok(comments
        .into_iter()
        .map(|comment| (comment.line_in(source), comment.text))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str) -> SourceFile {
        SourceFile {
            path: path.to_string(),
            bytes: text.as_bytes().to_vec(),
        }
    }

    fn approve(path: &str, text: &str) -> Exceptions {
        Exceptions::read(&format!(
            "[[comment]]\npath = \"{path}\"\ntext = \"{text}\"\nreason = \"a\"\napproved-by = \"b\"\napproved-on = \"c\"\n"
        ))
        .unwrap()
    }

    #[test]
    fn a_comment_shows_with_its_path_and_line() {
        let files = [file("a.rs", "fn a() {}\n// one\n")];
        assert_eq!(problems(&files, &Exceptions::default()), ["a.rs:2: // one"]);
    }

    #[test]
    fn an_approval_covers_one_comment_in_one_file() {
        let files = [file("a.sh", "# one\n# one\n"), file("b.sh", "# one\n")];
        assert_eq!(
            problems(&files, &approve("a.sh", "# one")),
            ["a.sh:2: # one", "b.sh:1: # one"]
        );
    }

    #[test]
    fn an_approval_with_no_comment_fails() {
        let found = problems(&[file("a.sh", "echo a\n")], &approve("a.sh", "# one"));
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("a.sh has no comment \"# one\". Remove its entry."));
    }

    #[test]
    fn a_file_that_is_not_ours_is_skipped_and_must_exist() {
        let entry = "[[not-our-file]]\npath = \"a.toml\"\nreason = \"A copy.\"\n";
        let exceptions = Exceptions::read(entry).unwrap();
        assert!(problems(&[file("a.toml", "# one\n")], &exceptions).is_empty());
        assert!(problems(&[], &exceptions)[0].contains("a.toml doesn't exist"));
    }

    #[test]
    fn a_new_kind_of_file_fails() {
        let found = problems(&[file("a.py", "a = 1\n")], &Exceptions::default());
        assert!(found[0].contains("a.py: the check doesn't know this kind of file"));
    }
}
