const LONGEST_NAME: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HowWell {
    WholeName,
    SameStart,
    SameStartInOtherCase,
    StartsOfWords,
    LettersInOrder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameMatch {
    pub how_well: HowWell,
    pub letters: Vec<usize>,
}

pub fn is_part_of_a_word(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '$')
}

pub fn word_before(text: &str) -> &str {
    let rest = text.trim_end_matches(is_part_of_a_word);
    &text[rest.len()..]
}

pub fn match_name(typed: &str, name: &str) -> Option<NameMatch> {
    let typed_letters: Vec<char> = typed.chars().collect();
    let name_letters: Vec<(usize, char)> = name.char_indices().take(LONGEST_NAME).collect();
    let letters = Letters {
        typed: &typed_letters,
        name: &name_letters,
    };
    let (how_well, found) = if let Some(found) = letters.at_the_start() {
        let how_well = if name == typed {
            HowWell::WholeName
        } else if name.starts_with(typed) {
            HowWell::SameStart
        } else {
            HowWell::SameStartInOtherCase
        };
        (how_well, found)
    } else if let Some(found) = letters.at_the_starts_of_words() {
        (HowWell::StartsOfWords, found)
    } else {
        (HowWell::LettersInOrder, letters.in_order()?)
    };
    Some(NameMatch {
        how_well,
        letters: found.into_iter().map(|at| name_letters[at].0).collect(),
    })
}

struct Letters<'a> {
    typed: &'a [char],
    name: &'a [(usize, char)],
}

impl Letters<'_> {
    fn is_same(&self, typed: usize, at: usize) -> bool {
        let (left, right) = (self.typed[typed], self.name[at].1);
        left == right || left.to_lowercase().eq(right.to_lowercase())
    }

    fn starts_a_word(&self, at: usize) -> bool {
        let letter = self.name[at].1;
        let before = at.checked_sub(1).map(|before| self.name[before].1);
        before.is_none_or(|before| {
            !before.is_alphanumeric() || (letter.is_uppercase() && !before.is_uppercase())
        })
    }

    fn at_the_start(&self) -> Option<Vec<usize>> {
        let fits = self.typed.len() <= self.name.len();
        (fits && (0..self.typed.len()).all(|at| self.is_same(at, at)))
            .then(|| (0..self.typed.len()).collect())
    }

    fn at_the_starts_of_words(&self) -> Option<Vec<usize>> {
        let can_go_on = self.where_the_rest_fits();
        let next_start = |typed: usize, from: usize| {
            (from..self.name.len()).find(|at| self.starts_a_word(*at) && can_go_on[typed][*at])
        };
        let mut found = vec![next_start(0, 0)?];
        for typed in 1..self.typed.len() {
            let next = found[typed - 1] + 1;
            let goes_on = can_go_on[typed].get(next) == Some(&true);
            found.push(if goes_on {
                next
            } else {
                next_start(typed, next)?
            });
        }
        Some(found)
    }

    fn where_the_rest_fits(&self) -> Vec<Vec<bool>> {
        let mut fits = vec![vec![true; self.name.len() + 1]];
        for typed in (0..self.typed.len()).rev() {
            let rest = &fits[fits.len() - 1];
            let is_last = typed + 1 == self.typed.len();
            let mut row = vec![false; self.name.len() + 1];
            let mut a_later_word_fits = false;
            for at in (0..self.name.len()).rev() {
                let rest_fits = is_last || rest[at + 1] || a_later_word_fits;
                row[at] = rest_fits && self.is_same(typed, at);
                a_later_word_fits |= rest[at] && self.starts_a_word(at);
            }
            fits.push(row);
        }
        fits.reverse();
        fits
    }

    fn in_order(&self) -> Option<Vec<usize>> {
        let mut found: Vec<usize> = Vec::with_capacity(self.typed.len());
        for typed in 0..self.typed.len() {
            let from = found.last().map_or(0, |last| last + 1);
            let next = (from..self.name.len())
                .find(|at| self.is_same(typed, *at) && (typed > 0 || self.starts_a_word(*at)))?;
            found.push(next);
        }
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn how_well(typed: &str, name: &str) -> Option<HowWell> {
        match_name(typed, name).map(|found| found.how_well)
    }

    fn letters(typed: &str, name: &str) -> Vec<usize> {
        match_name(typed, name).unwrap().letters
    }

    #[test]
    fn a_better_match_comes_first() {
        let names = ["wih", "wihout", "Wih", "isWih", "wait_with"];
        let found = names.map(|name| how_well("wih", name).unwrap());
        let expected = [
            HowWell::WholeName,
            HowWell::SameStart,
            HowWell::SameStartInOtherCase,
            HowWell::StartsOfWords,
            HowWell::LettersInOrder,
        ];
        assert_eq!(found, expected);
        assert!(found.is_sorted());
    }

    #[test]
    fn letters_match_at_the_starts_of_words() {
        assert_eq!(letters("fs", "from_secs"), [0, 5]);
        assert_eq!(letters("fromSe", "from_secs"), [0, 1, 2, 3, 5, 6]);
        assert_eq!(letters("mD", "MAX_DELAY"), [0, 4]);
        assert_eq!(letters("gebi", "getElementById"), [0, 1, 10, 12]);
        assert_eq!(
            how_well("gebi", "getElementById"),
            Some(HowWell::StartsOfWords)
        );
    }

    #[test]
    fn the_first_letter_must_start_a_word() {
        assert_eq!(how_well("etry", "withRetry"), None);
        assert_eq!(how_well("retry", "withRetry"), Some(HowWell::StartsOfWords));
        assert_eq!(how_well("zq", "withRetry"), None);
        assert_eq!(how_well("withRetryAgain", "withRetry"), None);
    }

    #[test]
    fn every_name_matches_before_you_type() {
        assert_eq!(how_well("", "from_secs"), Some(HowWell::SameStart));
        assert!(letters("", "from_secs").is_empty());
    }

    #[test]
    fn letters_are_places_in_bytes() {
        assert_eq!(letters("éb", "Été_bus"), [0, 6]);
        assert!(
            letters("a", "aé")
                .iter()
                .all(|at| "aé".is_char_boundary(*at))
        );
    }

    #[test]
    fn a_name_made_to_be_slow_is_fast() {
        let name = "a_".repeat(LONGEST_NAME);
        let typed = format!("{}b", "a".repeat(LONGEST_NAME / 4));
        assert_eq!(how_well(&typed, &name), None);
    }

    #[test]
    fn the_word_before_the_caret() {
        assert_eq!(word_before("await wi"), "wi");
        assert_eq!(word_before("this.items."), "");
        assert_eq!(word_before("$el"), "$el");
        assert_eq!(word_before("été"), "été");
    }
}
