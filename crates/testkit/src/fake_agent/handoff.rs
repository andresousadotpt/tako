use super::script::Handoff;

impl Handoff {
    pub fn markdown(&self) -> String {
        let mut text = format!("## Summary\n\n{}\n\n## Decisions\n", self.summary);
        text.push_str(&list(&self.decisions));
        if !self.files.is_empty() {
            text.push_str("\n## Files\n");
            text.push_str(&list(&self.files));
        }
        text
    }
}

fn list(items: &[String]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = items.iter().map(|item| format!("- {item}\n")).collect();
    format!("\n{}", lines.concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handoff(decisions: &[&str], files: &[&str]) -> Handoff {
        Handoff {
            summary: "The retry goes in `src/http/client.rs`.".to_string(),
            decisions: decisions.iter().map(|item| item.to_string()).collect(),
            files: files.iter().map(|item| item.to_string()).collect(),
        }
    }

    #[test]
    fn writes_the_summary_decisions_and_files() {
        let text = handoff(
            &["Retry only on 429 and 5xx."],
            &[".tako/handoffs/reader-1.md"],
        )
        .markdown();
        assert_eq!(
            text,
            "## Summary\n\nThe retry goes in `src/http/client.rs`.\n\n## Decisions\n\n- Retry only on 429 and 5xx.\n\n## Files\n\n- .tako/handoffs/reader-1.md\n"
        );
    }

    #[test]
    fn keeps_an_empty_decisions_list_and_leaves_out_files() {
        let text = handoff(&[], &[]).markdown();
        assert_eq!(
            text,
            "## Summary\n\nThe retry goes in `src/http/client.rs`.\n\n## Decisions\n"
        );
    }
}
