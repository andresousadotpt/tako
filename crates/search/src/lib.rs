mod shown_line;
pub mod text;

use std::cmp::Reverse;

use frizbee::{CaseMatching, Config, Matcher, Pattern, Scoring, SortStrategy};

pub use shown_line::ShownLine;

const MAX_THREADS: usize = 4;
const START_BONUS: u32 = 1 << 16;
const EXACT_BONUS: u32 = 2 << 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ranked {
    pub index: usize,
    pub score: u32,
}

pub fn rank<S: AsRef<str> + Sync>(query: &str, items: &[S], limit: usize) -> Vec<Ranked> {
    let query = query.trim();
    let mut ranked: Vec<Ranked> = matcher(query)
        .match_list_parallel(items, MAX_THREADS)
        .into_iter()
        .map(|found| {
            let index = found.index as usize;
            let bonus = name_bonus(query, items[index].as_ref());
            Ranked {
                index,
                score: u32::from(found.score) + bonus,
            }
        })
        .collect();
    keep_best(&mut ranked, limit);
    ranked
}

fn matcher(query: &str) -> Matcher {
    let words: Vec<Pattern> = query.split_whitespace().map(Pattern::from).collect();
    let scoring = Scoring {
        matching_case_bonus: 0,
        exact_match_bonus: 0,
        ..Scoring::default()
    };
    let config = Config::default()
        .scoring(scoring)
        .casing(CaseMatching::Ignore)
        .sort(SortStrategy::IndexAsc);
    Matcher::from_patterns(&words, &config)
}

fn name_bonus(query: &str, name: &str) -> u32 {
    let mut rest = lowercase(name);
    let starts_with_query = lowercase(query).all(|letter| rest.next() == Some(letter));
    match (starts_with_query, rest.next()) {
        (true, None) => EXACT_BONUS,
        (true, Some(_)) => START_BONUS,
        (false, _) => 0,
    }
}

fn lowercase(text: &str) -> impl Iterator<Item = char> {
    text.chars().flat_map(char::to_lowercase)
}

fn keep_best(ranked: &mut Vec<Ranked>, limit: usize) {
    let best_first = |found: &Ranked| (Reverse(found.score), found.index);
    if ranked.len() > limit {
        ranked.select_nth_unstable_by_key(limit, best_first);
        ranked.truncate(limit);
    }
    ranked.sort_unstable_by_key(best_first);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG_LIST: usize = 20_000;

    #[test]
    fn a_long_list_ranks_like_a_short_one() {
        let items: Vec<String> = (0..LONG_LIST)
            .map(|index| format!("src/{index}/client.ts"))
            .collect();
        let best = rank("client.ts", &items, 3);
        let order: Vec<usize> = best.iter().map(|found| found.index).collect();
        assert_eq!(order, [0, 1, 2]);
        assert_eq!(best, rank("client.ts", &items[..3], 3));
    }
}
