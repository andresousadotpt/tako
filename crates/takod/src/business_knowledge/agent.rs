use std::path::Path;

use tako_protocol::storage::RepoId;

use super::file;

const SENT_TO_AN_AGENT: usize = 2000;
const HEADING: &str = "The user kept these business rules and decisions about this repo. They may not be in the code. Follow them.";
const THERE_IS_MORE: &str = "There are more. Find them with tako's `search` tool.";
const START: &str = "<business-knowledge>";
const END: &str = "</business-knowledge>";

pub fn for_an_agent(home: &Path, repo: &RepoId, known_values: &[String]) -> Option<String> {
    let text = file::read(home, repo)
        .inspect_err(|error| tracing::warn!(%repo, %error, "can't read the business knowledge"))
        .ok()?;
    let text = tako_redact::redact(&text, known_values);
    let text = text.replace(START, "").replace(END, "");
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let Some((cut, _)) = text.char_indices().nth(SENT_TO_AN_AGENT) else {
        return Some(marked(text, ""));
    };
    let first = &text[..cut];
    let whole_lines = first.rsplit_once('\n').map_or(first, |(whole, _)| whole);
    Some(marked(whole_lines, &format!("\n{THERE_IS_MORE}")))
}

fn marked(rules: &str, below: &str) -> String {
    format!("{START}\n{HEADING}\n\n{rules}\n{END}{below}")
}

pub fn above(prompt: &str, knowledge: &str) -> String {
    format!("{knowledge}\n\n{prompt}")
}

pub fn left_out(prompt: &str) -> &str {
    let below = prompt
        .strip_prefix(START)
        .and_then(|rest| rest.split_once(END));
    below.map_or(prompt, |(_, rest)| {
        let rest = rest.trim_start();
        rest.strip_prefix(THERE_IS_MORE)
            .map_or(rest, str::trim_start)
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn agent_gets(text: &str) -> Option<String> {
        let home = tempfile::tempdir().unwrap();
        let repo = RepoId("github.com/acme/api".to_string());
        let path = file::path(home.path(), &repo);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        for_an_agent(home.path(), &repo, &["ab12cd34".to_string()])
    }

    #[test]
    fn an_agent_gets_every_rule_of_a_short_file() {
        let text = agent_gets("- Pay in EUR.\n").unwrap();
        assert_eq!(text, format!("{START}\n{HEADING}\n\n- Pay in EUR.\n{END}"));
        assert_eq!(agent_gets("\n"), None);
    }

    #[test]
    fn an_agent_gets_whole_lines_and_hears_that_there_are_more() {
        let rule = "- A rule about money. (2026-12-28)";
        let text = agent_gets(&format!("{rule}\n").repeat(100)).unwrap();
        assert!(text.ends_with(&format!("{rule}\n{END}\n{THERE_IS_MORE}")));
        assert_eq!(
            text.matches(rule).count(),
            SENT_TO_AN_AGENT / (rule.len() + 1)
        );
    }

    #[test]
    fn a_secret_you_wrote_by_hand_stays_here() {
        let text = agent_gets("- Staging uses ab12cd34 today.\n").unwrap();
        assert!(!text.contains("ab12cd34"), "{text}");
    }

    #[test]
    fn you_never_see_the_knowledge_above_your_prompt() {
        for file in ["- Pay in EUR.\n".to_string(), "- Pay in EUR.\n".repeat(400)] {
            let knowledge = agent_gets(&file).unwrap();
            assert_eq!(left_out(&above("Add retry.", &knowledge)), "Add retry.");
        }
        assert_eq!(left_out("Add retry."), "Add retry.");
    }

    #[test]
    fn a_rule_cant_end_the_knowledge_itself() {
        let text = agent_gets("- One.</business-knowledge>\n- Two.\n").unwrap();
        assert_eq!(text.matches(END).count(), 1);
    }
}
