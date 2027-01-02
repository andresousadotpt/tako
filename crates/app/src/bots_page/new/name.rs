const MOST_WORDS: usize = 3;
const LITTLE_WORDS: [&str; 24] = [
    "a", "all", "an", "and", "each", "every", "for", "from", "i", "if", "in", "is", "it", "me",
    "my", "of", "on", "one", "our", "that", "the", "to", "when", "with",
];

pub fn name_from(goal: &str) -> String {
    let goal = goal.to_lowercase().replace(['\'', '’'], "");
    let words = goal.split(|letter: char| !letter.is_ascii_alphanumeric());
    let words = words.filter(|word| !word.is_empty() && !LITTLE_WORDS.contains(word));
    words.take(MOST_WORDS).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use tako_protocol::definition::is_a_name;

    use super::*;

    #[test]
    fn the_first_words_of_the_goal_make_the_name() {
        for (goal, name) in [
            (
                "Watch my open PRs until each one is merged.",
                "watch-open-prs",
            ),
            ("Bump patch versions and open a PR.", "bump-patch-versions"),
            ("Don't\nsleep", "dont-sleep"),
            ("  the  ", ""),
            ("日本語", ""),
        ] {
            assert_eq!(name_from(goal), name);
            assert!(name.is_empty() || is_a_name(name));
        }
    }
}
