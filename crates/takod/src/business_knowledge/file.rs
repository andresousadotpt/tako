use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use tako_protocol::storage::RepoId;
use time::{Date, OffsetDateTime};

use crate::atomic;
use crate::index::KNOWLEDGE_FILE;
use crate::trust::record::repo_folder;

const LONGEST_DATE: usize = "2026-12-28".len();

pub fn path(home: &Path, repo: &RepoId) -> PathBuf {
    repo_folder(home, repo).join(KNOWLEDGE_FILE)
}

pub fn read(home: &Path, repo: &RepoId) -> io::Result<String> {
    match fs::read_to_string(path(home, repo)) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        read => read,
    }
}

pub fn on_one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    let marks = ["- ", "* ", "> "];
    let without_mark = marks.iter().find_map(|mark| line.strip_prefix(mark));
    without_mark.unwrap_or(&line).trim().to_string()
}

pub fn has(text: &str, rule: &str) -> bool {
    rules_in(text).any(|kept| kept == rule)
}

pub fn rules_in(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(rule_on)
}

pub fn add(home: &Path, repo: &RepoId, rule: &str) -> io::Result<()> {
    let text = read(home, repo)?;
    if has(&text, rule) {
        return Ok(());
    }
    let file = path(home, repo);
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let line = line_for(rule, OffsetDateTime::now_utc().date());
    let starts_a_line = text.is_empty() || text.ends_with('\n');
    let line = if starts_a_line {
        line
    } else {
        format!("\n{line}")
    };
    let mut file = OpenOptions::new().append(true).create(true).open(file)?;
    file.write_all(line.as_bytes())
}

pub fn take_back(home: &Path, repo: &RepoId, rule: &str) -> io::Result<()> {
    let text = read(home, repo)?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let Some(place) = lines.iter().rposition(|line| rule_on(line) == Some(rule)) else {
        return Ok(());
    };
    let kept = [&lines[..place], &lines[place + 1..]].concat().concat();
    atomic::replace_file(&path(home, repo), kept.as_bytes())
}

fn line_for(rule: &str, date: Date) -> String {
    format!("- {rule} ({date})\n")
}

fn rule_on(line: &str) -> Option<&str> {
    let line = line.trim().strip_prefix("- ")?;
    let without_date = line
        .strip_suffix(')')
        .and_then(|line| line.rsplit_once(" ("))
        .filter(|(_, date)| is_a_date(date))
        .map(|(rule, _)| rule);
    Some(without_date.unwrap_or(line))
}

fn is_a_date(text: &str) -> bool {
    let is_part_of_a_date = |character: char| character.is_ascii_digit() || character == '-';
    text.len() == LONGEST_DATE && text.chars().all(is_part_of_a_date)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: &str = "A write must never go out twice.";

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn with_text(text: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(repo_folder(home.path(), &repo())).unwrap();
        fs::write(path(home.path(), &repo()), text).unwrap();
        home
    }

    fn text_in(home: &tempfile::TempDir) -> String {
        read(home.path(), &repo()).unwrap()
    }

    #[test]
    fn a_rule_goes_at_the_end_with_its_date_once() {
        let home = tempfile::tempdir().unwrap();
        for _ in 0..2 {
            add(home.path(), &repo(), RULE).unwrap();
        }
        let today = OffsetDateTime::now_utc().date();
        assert_eq!(text_in(&home), format!("- {RULE} ({today})\n"));
    }

    #[test]
    fn your_own_lines_stay_as_they_are() {
        let home = with_text("# Mine\n\n- Users can have two teams.\nNo mark here");
        add(home.path(), &repo(), RULE).unwrap();
        let text = text_in(&home);
        assert!(text.starts_with("# Mine\n\n- Users can have two teams.\nNo mark here\n- A write"));
        take_back(home.path(), &repo(), RULE).unwrap();
        let before = "# Mine\n\n- Users can have two teams.\nNo mark here\n";
        assert_eq!(text_in(&home), before);
        take_back(home.path(), &repo(), RULE).unwrap();
        assert_eq!(text_in(&home), before);
    }

    #[test]
    fn a_rule_with_brackets_at_its_end_keeps_them() {
        assert_eq!(
            rule_on("- Pay in EUR (not USD)"),
            Some("Pay in EUR (not USD)")
        );
        assert_eq!(rule_on("- Pay in EUR (2026-12-28)\n"), Some("Pay in EUR"));
        assert_eq!(rule_on("Pay in EUR"), None);
    }

    #[test]
    fn a_rule_is_one_line_with_no_mark() {
        assert_eq!(on_one_line("  - Pay in\n  EUR. "), "Pay in EUR.");
    }
}
