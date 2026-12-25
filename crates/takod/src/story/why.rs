use tako_protocol::story::{Why, WhyFrom};

use super::Change;

const MAX_PROMPT: usize = 300;

pub fn from_prompt(prompt: &str, known_values: &[impl AsRef<str>]) -> Option<String> {
    plain_text(prompt, MAX_PROMPT, known_values)
}

pub fn plain_text(text: &str, limit: usize, known_values: &[impl AsRef<str>]) -> Option<String> {
    let redacted = tako_redact::redact(text, known_values);
    let shown = cut(redacted.trim(), limit);
    (!shown.is_empty()).then_some(shown)
}

fn cut(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let start = start_with_whole_words(text, limit - 1);
    format!("{}…", start.trim_end())
}

fn start_with_whole_words(text: &str, limit: usize) -> &str {
    let end = text
        .char_indices()
        .nth(limit)
        .map_or(text.len(), |(end, _)| end);
    let (start, rest) = text.split_at(end);
    if rest.starts_with(char::is_whitespace) {
        return start;
    }
    let whole_words = start.trim_end_matches(|letter: char| !letter.is_whitespace());
    let mut words = text[whole_words.len()..].split(char::is_whitespace);
    let is_too_long = |word: &str| word.chars().count() > limit;
    if words.next().is_some_and(is_too_long) {
        return start;
    }
    whole_words
}

pub fn of_all(changes: &[&Change], prompt: Option<&str>) -> Vec<Why> {
    let whys: Vec<Option<Why>> = changes.iter().map(|change| of(change, prompt)).collect();
    if let Some(shared) = shared_by_all(&whys) {
        return vec![Why {
            repo: None,
            ..shared.clone()
        }];
    }
    let mut different = Vec::new();
    for why in whys.into_iter().flatten() {
        if !different.contains(&why) {
            different.push(why);
        }
    }
    different
}

fn shared_by_all(whys: &[Option<Why>]) -> Option<&Why> {
    let first = whys.first()?.as_ref()?;
    let is_shared = |why: &Option<Why>| why.as_ref().is_some_and(|why| says_the_same(why, first));
    whys.iter().all(is_shared).then_some(first)
}

fn says_the_same(why: &Why, other: &Why) -> bool {
    why.text == other.text && why.from == other.from
}

fn of(change: &Change, prompt: Option<&str>) -> Option<Why> {
    let written = change.story_file.as_ref().and_then(|file| file.why.clone());
    let (text, from) = match (written, &change.title) {
        (Some(text), _) => (text, WhyFrom::Writer),
        (None, Some(title)) => (title.clone(), WhyFrom::Title),
        (None, None) => (prompt?.to_string(), WhyFrom::Prompt),
    };
    Some(Why {
        text,
        repo: Some(change.repo.clone()),
        from,
    })
}

#[cfg(test)]
mod tests {
    use super::super::samples::{change, story_file};
    use tako_protocol::storage::RepoId;

    use super::*;

    fn because(repo: &str, why: &str) -> Change {
        Change {
            story_file: Some(story_file(&format!("why: {why}"))),
            ..change(repo, &["a.rs"])
        }
    }

    fn why(repo: Option<&str>, text: &str, from: WhyFrom) -> Why {
        Why {
            text: text.to_string(),
            repo: repo.map(|repo| RepoId(repo.to_string())),
            from,
        }
    }

    #[test]
    fn one_repo_shows_one_why_with_no_repo() {
        let api = because("api", "Retry");
        assert_eq!(
            of_all(&[&api], Some("Prompt")),
            [why(None, "Retry", WhyFrom::Writer)]
        );
    }

    #[test]
    fn repos_that_say_the_same_share_one_why() {
        let (api, web) = (because("api", "Retry"), because("web", "Retry"));
        assert_eq!(
            of_all(&[&api, &web], None),
            [why(None, "Retry", WhyFrom::Writer)]
        );
    }

    #[test]
    fn a_pull_request_shows_its_title_and_not_your_prompt() {
        let theirs = Change {
            title: Some("Fix retry".to_string()),
            ..change("api", &["a.rs"])
        };
        assert_eq!(
            of_all(&[&theirs], Some("Is this safe?")),
            [why(None, "Fix retry", WhyFrom::Title)]
        );
    }

    #[test]
    fn whys_that_differ_name_their_repo() {
        let (api, web) = (because("api", "Retry"), because("web", "Show it"));
        let docs = change("docs", &["a.md"]);
        assert_eq!(
            of_all(&[&api, &web, &docs], Some("Add a retry")),
            [
                why(Some("api"), "Retry", WhyFrom::Writer),
                why(Some("web"), "Show it", WhyFrom::Writer),
                why(Some("docs"), "Add a retry", WhyFrom::Prompt),
            ]
        );
        assert_eq!(
            of_all(&[&api, &docs], None),
            [why(Some("api"), "Retry", WhyFrom::Writer)]
        );
    }

    #[test]
    fn two_worktrees_of_a_repo_say_the_same_why_once() {
        let (one, two) = (because("api", "Retry"), because("api", "Retry"));
        let web = because("web", "Show it");
        assert_eq!(
            of_all(&[&one, &two, &web], None),
            [
                why(Some("api"), "Retry", WhyFrom::Writer),
                why(Some("web"), "Show it", WhyFrom::Writer),
            ]
        );
    }

    #[test]
    fn with_no_why_in_the_file_the_prompt_is_the_why() {
        let api = change("api", &["a.rs"]);
        assert_eq!(
            of_all(&[&api], Some("Add a retry")),
            [why(None, "Add a retry", WhyFrom::Prompt)]
        );
        assert!(of_all(&[&api], None).is_empty());
    }

    #[test]
    fn a_prompt_is_redacted_and_then_cut() {
        const TOKEN: &str = "sample-token-value";
        let long = "é".repeat(400);
        let shown = from_prompt(&long, &[TOKEN]).unwrap();
        assert_eq!(shown, format!("{}…", "é".repeat(MAX_PROMPT - 1)));
        assert_eq!(from_prompt(&shown, &[TOKEN]), Some(shown));
        let whole = "é".repeat(MAX_PROMPT);
        assert_eq!(from_prompt(&whole, &[TOKEN]), Some(whole));
        let before = "a".repeat(MAX_PROMPT - 5);
        let shown = from_prompt(&format!("{before} {TOKEN}"), &[TOKEN]).unwrap();
        assert!(!shown.contains(&TOKEN[..4]), "{shown}");
        assert_eq!(from_prompt(" \n", &[TOKEN]), None);
    }

    #[test]
    fn a_long_text_is_cut_at_a_whole_word() {
        assert_eq!(cut("one two three", 13), "one two three");
        assert_eq!(cut("one two three", 12), "one two…");
        assert_eq!(cut("one two three", 8), "one two…");
        assert_eq!(cut("one two three", 7), "one…");
        assert_eq!(cut("one two\n\nthree", 10), "one two…");
        assert_eq!(cut("één twéé drie", 9), "één twéé…");
        assert_eq!(cut("één twéé drie", 8), "één…");
    }

    #[test]
    fn a_word_longer_than_the_limit_is_cut_inside_the_word() {
        assert_eq!(cut("éééééééééé", 6), "ééééé…");
        assert_eq!(cut("éééééé drie", 6), "ééééé…");
        assert_eq!(cut("see éééééééééé", 9), "see éééé…");
        assert_eq!(cut("see éééé", 7), "see…");
        assert_eq!(cut("🐙🐙🐙🐙", 3), "🐙🐙…");
    }

    #[test]
    fn a_long_prompt_keeps_at_most_300_characters_and_no_part_of_a_word() {
        let prompt = "Send a key with each batch. ".repeat(20);
        let shown = from_prompt(&prompt, &[""; 0]).unwrap();
        assert!(shown.chars().count() <= MAX_PROMPT);
        let start = shown.strip_suffix('…').unwrap();
        assert!(prompt[start.len()..].starts_with(' '), "{shown}");
        assert_eq!(from_prompt(&shown, &[""; 0]), Some(shown));
    }

    #[test]
    fn an_empty_why_in_the_file_is_no_why() {
        let api = because("api", "' '");
        assert_eq!(
            of_all(&[&api], Some("Prompt")),
            [why(None, "Prompt", WhyFrom::Prompt)]
        );
    }
}
