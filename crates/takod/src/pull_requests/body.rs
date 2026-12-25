use std::path::Path;

use tako_protocol::story::{DiffStory, StoryEntry};

const HEADING: &str = "**In this repo**";
const MAX_LINES: usize = 20;

pub fn text(summary: &str, story: Option<&DiffStory>, worktree: &Path) -> String {
    let lines = story
        .map(|story| lines_of(story, worktree))
        .unwrap_or_default();
    let summary = summary.trim();
    if lines.is_empty() {
        return format!("{summary}\n");
    }
    format!("{summary}\n\n{HEADING}\n\n{}\n", lines.join("\n"))
}

fn lines_of(story: &DiffStory, worktree: &Path) -> Vec<String> {
    let entries = story.main.iter().chain(&story.side_effects);
    let mut lines: Vec<String> = entries
        .filter(|entry| entry.worktree == worktree)
        .flat_map(lines_of_entry)
        .collect();
    if lines.len() > MAX_LINES {
        let more = lines.len() - MAX_LINES;
        lines.truncate(MAX_LINES);
        lines.push(format!("- and {more} more"));
    }
    lines
}

fn lines_of_entry(entry: &StoryEntry) -> Vec<String> {
    match &entry.what {
        Some(what) => vec![format!("- {}", without_html(what))],
        None => entry
            .paths
            .iter()
            .map(|path| format!("- {}", as_code(path)))
            .collect(),
    }
}

pub fn without_html(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<&str>>().join(" ");
    one_line.replace('<', "&lt;")
}

fn as_code(path: &str) -> String {
    let shown: String = path
        .chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect();
    let fence = "`".repeat(longest_run_of_backticks(&shown) + 1);
    if fence.len() == 1 {
        format!("`{shown}`")
    } else {
        format!("{fence} {shown} {fence}")
    }
}

fn longest_run_of_backticks(text: &str) -> usize {
    text.split(|letter| letter != '`')
        .map(str::len)
        .max()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use tako_protocol::storage::RepoId;

    use super::*;

    fn entry(worktree: &str, what: Option<&str>, paths: &[&str]) -> StoryEntry {
        StoryEntry {
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: worktree.into(),
            what: what.map(str::to_string),
            paths: paths.iter().map(|path| path.to_string()).collect(),
        }
    }

    #[test]
    fn holds_your_summary_then_the_repos_part_of_the_story() {
        let story = DiffStory {
            main: vec![
                entry("/w/sync", None, &["src/sync/client.ts"]),
                entry("/w/api", None, &["routes/sync.ts"]),
            ],
            side_effects: vec![entry(
                "/w/sync",
                Some("4 new tests, 1 changed mock"),
                &["tests/a.ts", "tests/b.ts"],
            )],
            ..DiffStory::default()
        };
        assert_eq!(
            text("Uploads retry now.\n\n", Some(&story), Path::new("/w/sync")),
            "Uploads retry now.\n\n**In this repo**\n\n- `src/sync/client.ts`\n- 4 new tests, 1 changed mock\n"
        );
        assert_eq!(
            text("Uploads retry now.", Some(&story), Path::new("/w/web")),
            "Uploads retry now.\n"
        );
        assert_eq!(text("One", None, Path::new("/w/api")), "One\n");
    }

    #[test]
    fn hidden_characters_go_out_as_they_are() {
        let what = Some("New\u{200b} tests");
        let story = DiffStory {
            main: vec![
                entry("/w/api", None, &["a\u{3164}.ts"]),
                entry("/w/api", what, &["b.ts"]),
            ],
            ..DiffStory::default()
        };
        assert_eq!(
            text("Re\u{200b}try", Some(&story), Path::new("/w/api")),
            "Re\u{200b}try\n\n**In this repo**\n\n- `a\u{3164}.ts`\n- New\u{200b} tests\n"
        );
    }

    #[test]
    fn a_long_list_ends_with_how_many_more() {
        let paths: Vec<String> = (0..30).map(|number| format!("{number}.rs")).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let story = DiffStory {
            main: vec![entry("/w/api", None, &paths)],
            ..DiffStory::default()
        };
        let text = text("One", Some(&story), Path::new("/w/api"));
        assert!(text.ends_with("- `19.rs`\n- and 10 more\n"));
    }

    #[test]
    fn a_story_cant_write_a_links_block_or_leave_its_line() {
        assert_eq!(
            without_html("a\n<!-- tako:links -->"),
            "a &lt;!-- tako:links -->"
        );
        assert_eq!(as_code("a`b\nc"), "`` a`b c ``");
    }
}
