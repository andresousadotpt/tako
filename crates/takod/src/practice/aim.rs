use super::reviews::Rating;

const USUAL: f32 = 0.85;
const EASIER: f32 = 0.95;
const HARDER: f32 = 0.75;
const MISSES_THAT_MAKE_IT_EASIER: usize = 2;
const RIGHT_ONES_THAT_MAKE_IT_HARDER: usize = 6;

pub fn aim(newest_first: impl Iterator<Item = Rating>) -> f32 {
    let mut misses = newest_first
        .map(|rating| rating == Rating::Again)
        .peekable();
    let Some(newest_is_a_miss) = misses.peek().copied() else {
        return USUAL;
    };
    let in_a_row = misses
        .take_while(|is_a_miss| *is_a_miss == newest_is_a_miss)
        .count();
    if newest_is_a_miss && in_a_row >= MISSES_THAT_MAKE_IT_EASIER {
        EASIER
    } else if !newest_is_a_miss && in_a_row >= RIGHT_ONES_THAT_MAKE_IT_HARDER {
        HARDER
    } else {
        USUAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_about(newest_first: &[Rating], wanted: f32) {
        let aim = aim(newest_first.iter().copied());
        assert!((aim - wanted).abs() < 0.001, "{newest_first:?}: {aim}");
    }

    #[test]
    fn two_misses_make_it_easier_and_six_right_ones_harder() {
        is_about(&[], 0.85);
        is_about(&[Rating::Again], 0.85);
        is_about(&[Rating::Again; 2], 0.95);
        is_about(&[Rating::Good; 5], 0.85);
        is_about(&[Rating::Good; 6], 0.75);
        let mixed = [
            Rating::Hard,
            Rating::Easy,
            Rating::Good,
            Rating::Hard,
            Rating::Good,
            Rating::Good,
        ];
        is_about(&mixed, 0.75);
    }

    #[test]
    fn one_answer_the_other_way_ends_it() {
        is_about(&[Rating::Good, Rating::Again, Rating::Again], 0.85);
        let mut after_a_streak = vec![Rating::Again];
        after_a_streak.extend([Rating::Good; 9]);
        is_about(&after_a_streak, 0.85);
    }
}
