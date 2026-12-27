use serde::{Deserialize, Serialize};

pub const MOST_CHARS: usize = 8_000;

const SUMMARY: &str = "Summary";
const DECISIONS: &str = "Decisions";
const FILES: &str = "Files";
const FENCE: &str = "```";
const CUT: &str = "…";
const NONE: &str = "none";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handoff {
    pub summary: String,
    pub decisions: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Before,
    Summary,
    Decisions,
    Files,
}

impl Handoff {
    pub fn read(message: &str) -> Handoff {
        let mut before = Vec::new();
        let mut summary = Vec::new();
        let mut decisions = Vec::new();
        let mut files = Vec::new();
        let mut part = Part::Before;
        let mut in_code = false;
        for line in message.lines() {
            if line.trim_start().starts_with(FENCE) {
                in_code = !in_code;
            }
            if !in_code && let Some(next) = part_named_by(line) {
                part = next;
                continue;
            }
            match part {
                Part::Before => before.push(line),
                Part::Summary => summary.push(line),
                Part::Decisions => decisions.push(line),
                Part::Files => files.extend(file_in(line)),
            }
        }
        let summary = joined(&summary);
        Handoff {
            summary: if summary.is_empty() {
                joined(&before)
            } else {
                summary
            },
            decisions: joined(&decisions),
            files,
        }
    }

    pub fn is_too_long(&self) -> bool {
        self.chars() > MOST_CHARS
    }

    pub fn cut_to_fit(mut self, whole_message: String) -> Handoff {
        self.files.push(whole_message);
        let summary_chars = self.summary.chars().count();
        let others = self.chars() - summary_chars;
        let room = MOST_CHARS.saturating_sub(others);
        if summary_chars > room {
            let kept = room.saturating_sub(CUT.chars().count());
            self.summary = self.summary.chars().take(kept).collect();
            self.summary.push_str(CUT);
        }
        self
    }

    pub fn and(self, later: Handoff) -> Handoff {
        let both = |first: String, then: String| {
            let texts = [first, then];
            let filled: Vec<&str> = texts
                .iter()
                .map(String::as_str)
                .filter(|text| !text.is_empty())
                .collect();
            filled.join("\n\n")
        };
        Handoff {
            summary: both(self.summary, later.summary),
            decisions: both(self.decisions, later.decisions),
            files: self.files.into_iter().chain(later.files).collect(),
        }
    }

    pub fn without_summary(&self) -> Handoff {
        Handoff {
            summary: String::new(),
            ..self.clone()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.summary.is_empty() && self.decisions.is_empty() && self.files.is_empty()
    }

    pub fn has_no_decisions(&self) -> bool {
        self.decisions
            .lines()
            .map(|line| line.trim_matches(|sign: char| !sign.is_alphanumeric()))
            .all(|line| line.is_empty() || line.eq_ignore_ascii_case(NONE))
    }

    pub fn text(&self) -> String {
        let files: Vec<String> = self.files.iter().map(|file| format!("- {file}")).collect();
        [
            (SUMMARY, self.summary.as_str()),
            (DECISIONS, self.decisions.as_str()),
            (FILES, &files.join("\n")),
        ]
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(heading, text)| format!("## {heading}\n\n{text}"))
        .collect::<Vec<_>>()
        .join("\n\n")
    }

    fn chars(&self) -> usize {
        self.text().chars().count()
    }
}

fn part_named_by(line: &str) -> Option<Part> {
    let heading = line.strip_prefix('#')?.trim_start_matches('#');
    let name = heading.strip_prefix(' ')?.trim().trim_end_matches(':');
    [
        (SUMMARY, Part::Summary),
        (DECISIONS, Part::Decisions),
        (FILES, Part::Files),
    ]
    .into_iter()
    .find_map(|(known, part)| known.eq_ignore_ascii_case(name).then_some(part))
}

fn file_in(line: &str) -> Option<String> {
    let line = line.trim();
    let path = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?
        .trim()
        .trim_matches('`');
    (!path.is_empty()).then(|| path.to_string())
}

fn joined(lines: &[&str]) -> String {
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str = "I read the client.\n\n## Summary\n\nThe retry goes in `client.rs`.\n\n## Decisions\n\n- Retry only on 429.\n- Reuse `backoff`.\n\n## Files\n\n- `.tako/handoffs/map.md`\n* src/http/client.rs\n";

    fn long(chars: usize) -> Handoff {
        Handoff {
            summary: "é".repeat(chars),
            decisions: "- Retry only on 429.".to_string(),
            files: Vec::new(),
        }
    }

    #[test]
    fn a_message_with_the_three_headings_is_read_in_parts() {
        let handoff = Handoff::read(MESSAGE);

        assert_eq!(handoff.summary, "The retry goes in `client.rs`.");
        assert_eq!(
            handoff.decisions,
            "- Retry only on 429.\n- Reuse `backoff`."
        );
        assert_eq!(
            handoff.files,
            [".tako/handoffs/map.md", "src/http/client.rs"]
        );
        assert_eq!(Handoff::read(&handoff.text()), handoff);
    }

    #[test]
    fn a_message_with_no_headings_is_the_summary() {
        let message = "All done.\n\n## What I did\n\nI fixed it.";

        let handoff = Handoff::read(message);

        assert_eq!(handoff.summary, message);
        assert_eq!((handoff.decisions.as_str(), handoff.files.len()), ("", 0));
    }

    #[test]
    fn text_above_the_decisions_is_the_summary_when_no_heading_says_so() {
        let handoff = Handoff::read("I fixed it.\n\n### decisions:\n- Keep the name.");

        assert_eq!(handoff.summary, "I fixed it.");
        assert_eq!(handoff.decisions, "- Keep the name.");
    }

    #[test]
    fn a_heading_inside_code_is_code() {
        let handoff = Handoff::read("## Summary\n```md\n## Files\n- a.md\n```\nDone.");

        assert_eq!(handoff.summary, "```md\n## Files\n- a.md\n```\nDone.");
        assert!(handoff.files.is_empty());
    }

    #[test]
    fn only_a_handoff_over_the_limit_is_too_long() {
        let frame = long(0).chars() + "## Summary\n\n\n\n".chars().count();
        let at_the_limit = long(MOST_CHARS - frame);

        assert_eq!(at_the_limit.chars(), MOST_CHARS);
        assert!(!at_the_limit.is_too_long());
        assert!(long(MOST_CHARS - frame + 1).is_too_long());
    }

    #[test]
    fn a_cut_shortens_the_summary_and_keeps_the_decisions() {
        let whole = ".tako/handoffs/reader-1.md".to_string();

        let cut = long(MOST_CHARS * 2).cut_to_fit(whole.clone());

        assert_eq!(cut.chars(), MOST_CHARS);
        assert!(cut.summary.ends_with("é…"));
        assert_eq!(cut.decisions, "- Retry only on 429.");
        assert_eq!(cut.files, [whole]);
    }

    #[test]
    fn decisions_over_the_limit_are_never_cut() {
        let handoff = Handoff {
            decisions: "d".repeat(MOST_CHARS + 5),
            ..long(10)
        };

        let cut = handoff.clone().cut_to_fit("whole.md".to_string());

        assert_eq!(cut.decisions, handoff.decisions);
        assert_eq!(cut.summary, CUT);
    }

    #[test]
    fn a_handoff_that_says_none_has_no_decisions() {
        for decisions in ["", "- None.", "None", "*none*"] {
            let handoff = Handoff::read(&format!("## Summary\nDone.\n## Decisions\n{decisions}"));
            assert!(handoff.has_no_decisions(), "{decisions}");
        }
        for decisions in ["- None of the calls may retry.", "- Retry only on 429."] {
            let handoff = Handoff::read(&format!("## Decisions\n{decisions}"));
            assert!(!handoff.has_no_decisions(), "{decisions}");
        }
    }

    #[test]
    fn an_earlier_stage_gives_only_decisions_and_files() {
        let text = Handoff::read(MESSAGE).without_summary().text();

        assert!(text.starts_with("## Decisions"));
        assert!(text.contains("- .tako/handoffs/map.md"));
        assert!(Handoff::default().is_empty());
    }
}
