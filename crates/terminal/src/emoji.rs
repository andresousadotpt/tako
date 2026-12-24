use icu_properties::CodePointSetData;
use icu_properties::props::{Emoji, EmojiModifier, ExtendedPictographic, VariationSelector};

const EMOJI_STYLE: char = '\u{fe0f}';
const JOINER: char = '\u{200d}';
const KEYCAP: char = '\u{20e3}';

pub fn is_part_of_an_emoji(line: &[char], place: usize) -> bool {
    let (before, after) = line.split_at(place);
    match after {
        [EMOJI_STYLE, after @ ..] => is_styled(before, after),
        [JOINER, after @ ..] => ends_with_a_picture(before) && starts_with_a_picture(after),
        _ => false,
    }
}

fn is_styled(before: &[char], after: &[char]) -> bool {
    let is_the_only_style = !after.first().is_some_and(|next| is_style(*next));
    match (before, after) {
        ([.., '0'..='9' | '#' | '*'], [KEYCAP, ..]) => true,
        ([.., last], _) => is_the_only_style && is_picture(*last),
        _ => false,
    }
}

fn ends_with_a_picture(before: &[char]) -> bool {
    match before {
        [.., picture, last] if *last == EMOJI_STYLE || is_skin_tone(*last) => is_picture(*picture),
        [.., last] => is_picture(*last),
        [] => false,
    }
}

fn starts_with_a_picture(after: &[char]) -> bool {
    after.first().is_some_and(|next| is_picture(*next))
}

fn is_picture(char: char) -> bool {
    CodePointSetData::new::<Emoji>().contains(char)
        && CodePointSetData::new::<ExtendedPictographic>().contains(char)
}

fn is_skin_tone(char: char) -> bool {
    CodePointSetData::new::<EmojiModifier>().contains(char)
}

fn is_style(char: char) -> bool {
    CodePointSetData::new::<VariationSelector>().contains(char)
}
