const SHORT_FOR: [(&str, &str); 6] = [
    ("api", "API"),
    ("ci", "CI"),
    ("id", "ID"),
    ("pr", "PR"),
    ("prs", "PRs"),
    ("ui", "UI"),
];

pub fn in_words(file_name: &str) -> String {
    let words = file_name.split('-').enumerate();
    let words = words.map(|(place, word)| {
        let short = SHORT_FOR.iter().find(|(known, _)| *known == word);
        match short {
            Some((_, shown)) => shown.to_string(),
            None if place == 0 => with_a_capital(word),
            None => word.to_string(),
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn with_a_capital(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_reads_as_words() {
        for (name, words) in [
            ("nightly-backup-check", "Nightly backup check"),
            ("pr-watcher", "PR watcher"),
            ("fix-ci", "Fix CI"),
            ("helper", "Helper"),
            ("", ""),
        ] {
            assert_eq!(in_words(name), words);
        }
    }
}
