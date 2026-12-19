use std::collections::HashMap;

pub fn shannon(text: &str) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<char, usize> = HashMap::new();
    for character in text.chars() {
        *counts.entry(character).or_default() += 1;
    }
    let length = text.len() as f64;
    counts
        .values()
        .map(|count| {
            let frequency = *count as f64 / length;
            -frequency * frequency.log2()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_repeated_character_has_none() {
        assert_eq!(shannon("aaaa"), 0.0);
    }

    #[test]
    fn two_even_characters_have_one_bit() {
        assert_eq!(shannon("abab"), 1.0);
    }

    #[test]
    fn empty_text_has_none() {
        assert_eq!(shannon(""), 0.0);
    }
}
