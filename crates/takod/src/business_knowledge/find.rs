use std::collections::HashSet;

const RULE_WORDS: [&str; 4] = ["must", "never", "always", "only"];
const NOT_ALLOWED: &str = "not allowed";
const FENCE: &str = "```";
const SHORTEST_WORD: usize = 4;
const RULE_LENGTH: std::ops::RangeInclusive<usize> = 12..=300;
const COMMON_WORDS: [&str; 46] = [
    "about", "after", "again", "allowed", "also", "always", "been", "before", "both", "each",
    "every", "file", "files", "from", "have", "here", "into", "just", "like", "make", "more",
    "must", "need", "never", "only", "other", "please", "same", "should", "some", "sure", "than",
    "that", "their", "them", "then", "there", "they", "this", "want", "what", "when", "where",
    "which", "with", "your",
];

pub fn rules_in(prompt: &str) -> Vec<&str> {
    let mut is_code = false;
    let mut rules = Vec::new();
    for line in prompt.lines() {
        if line.trim_start().starts_with(FENCE) {
            is_code = !is_code;
        } else if !is_code {
            rules.extend(sentences(line).into_iter().filter(|line| is_a_rule(line)));
        }
    }
    rules
}

fn sentences(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    for (place, mark) in line.match_indices(['.', '!', '?']) {
        let end = place + mark.len();
        if line[end..].starts_with(char::is_whitespace) {
            found.push(line[start..end].trim());
            start = end;
        }
    }
    found.push(line[start..].trim());
    found
}

fn is_a_rule(sentence: &str) -> bool {
    let has_a_rule_word = words(sentence).any(|word| RULE_WORDS.contains(&word.as_str()))
        || sentence.to_lowercase().contains(NOT_ALLOWED);
    has_a_rule_word && !sentence.ends_with('?') && RULE_LENGTH.contains(&sentence.chars().count())
}

fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

pub fn telling_words(text: &str) -> HashSet<String> {
    words(text)
        .filter(|word| word.chars().count() >= SHORTEST_WORD)
        .filter(|word| !COMMON_WORDS.contains(&word.as_str()))
        .collect()
}

pub fn shares_a_word(wanted: &HashSet<String>, text: &str) -> bool {
    words(text).any(|word| wanted.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_sentence_with_the_rule() {
        let prompt =
            "Add retry with backoff to client.ts. A write must never go out twice. Thanks!";
        assert_eq!(rules_in(prompt), ["A write must never go out twice."]);
    }

    #[test]
    fn a_file_name_doesnt_end_a_sentence() {
        let prompt = "Only src/sync/client.ts may call fetch";
        assert_eq!(rules_in(prompt), [prompt]);
    }

    #[test]
    fn every_rule_word_counts_as_a_whole_word() {
        for rule in [
            "Refunds always go out in EUR.",
            "Refunds are not allowed on Sunday.",
            "ONLY admins see refunds.",
        ] {
            assert_eq!(rules_in(rule), [rule]);
        }
        for other in [
            "Fix the mustache template now.",
            "Why is it always red?",
            "Never.",
        ] {
            assert!(rules_in(other).is_empty(), "{other}");
        }
    }

    #[test]
    fn code_has_no_rules() {
        assert!(rules_in("Fix this:\n```\nlogin must always work\n```\n").is_empty());
    }

    #[test]
    fn common_words_tell_nothing_about_the_repo() {
        let wanted = telling_words("Only the queue must send this.");
        assert!(shares_a_word(&wanted, "How the Queue works"));
        assert!(!shares_a_word(&wanted, "You must never do this"));
    }
}
