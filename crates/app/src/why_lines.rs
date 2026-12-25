use tako_protocol::storage::RepoId;
use tako_protocol::story::{Why, WhyFrom};
use tako_terminal::visible_lines;

use crate::labels::FROM_YOUR_PROMPT;
use crate::labels::pull_request_story::FROM_ITS_TITLE;

#[derive(Debug, PartialEq, Eq)]
pub struct WhyLine<'a> {
    pub text: &'a str,
    pub repos: Vec<&'a RepoId>,
    pub from: WhyFrom,
}

pub fn of(whys: &[Why]) -> Vec<WhyLine<'_>> {
    let mut lines: Vec<WhyLine> = Vec::new();
    for why in whys {
        match lines.iter_mut().find(|line| line.is_the_prompt_of(why)) {
            Some(line) => line.repos.extend(&why.repo),
            None => lines.push(WhyLine::of(why)),
        }
    }
    lines
}

impl<'a> WhyLine<'a> {
    fn of(why: &'a Why) -> WhyLine<'a> {
        WhyLine {
            text: &why.text,
            repos: why.repo.iter().collect(),
            from: why.from,
        }
    }

    pub fn shown_text(&self) -> String {
        visible_lines(self.text)
    }

    pub fn mark(&self) -> Option<&'static str> {
        match self.from {
            WhyFrom::Writer => None,
            WhyFrom::Prompt => Some(FROM_YOUR_PROMPT),
            WhyFrom::Title => Some(FROM_ITS_TITLE),
        }
    }

    fn is_your_prompt(&self) -> bool {
        self.from == WhyFrom::Prompt
    }

    fn is_the_prompt_of(&self, why: &Why) -> bool {
        self.is_your_prompt() && why.from == WhyFrom::Prompt && self.text == why.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(repo: &str, text: &str, from: WhyFrom) -> Why {
        Why {
            text: text.to_string(),
            repo: Some(RepoId(repo.to_string())),
            from,
        }
    }

    fn shown(whys: &[Why]) -> Vec<String> {
        let show = |line: &WhyLine| {
            let repos: Vec<&str> = line.repos.iter().map(|repo| repo.0.as_str()).collect();
            format!("{}: {}", repos.join(" "), line.shown_text())
        };
        of(whys).iter().map(show).collect()
    }

    #[test]
    fn repos_that_share_your_prompt_share_a_line() {
        let whys = [
            why("api", "Add retry", WhyFrom::Prompt),
            why("sync", "Writes failed", WhyFrom::Writer),
            why("web", "Add retry", WhyFrom::Prompt),
            why("docs", "Add retry", WhyFrom::Prompt),
        ];
        assert_eq!(
            shown(&whys),
            ["api web docs: Add retry", "sync: Writes failed"]
        );
    }

    #[test]
    fn a_why_from_the_writer_keeps_its_own_line() {
        let whys = [
            why("api", "Add retry", WhyFrom::Writer),
            why("web", "Add retry", WhyFrom::Writer),
            why("docs", "Add retry", WhyFrom::Prompt),
        ];
        assert_eq!(
            shown(&whys),
            ["api: Add retry", "web: Add retry", "docs: Add retry"]
        );
    }

    #[test]
    fn a_why_shows_hidden_characters_and_keeps_its_line_breaks() {
        let why = why(
            "api",
            "Add\u{200b} retry\nand a \u{3164}test",
            WhyFrom::Writer,
        );
        assert_eq!(
            shown(&[why]),
            ["api: Add<U+200B> retry\nand a <U+3164>test"]
        );
    }

    #[test]
    fn a_why_for_every_repo_has_no_repo() {
        let shared = Why {
            repo: None,
            ..why("api", "Add retry", WhyFrom::Prompt)
        };
        assert_eq!(shown(&[shared]), [": Add retry"]);
        assert!(of(&[]).is_empty());
    }
}
