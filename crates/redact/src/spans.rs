use std::ops::Range;

pub fn replace(text: &str, mut ranges: Vec<Range<usize>>, marker: &str) -> String {
    ranges.sort_by_key(|range| range.start);
    let mut output = String::with_capacity(text.len());
    let mut copied_up_to = 0;
    for range in ranges {
        let range = widen_to_char_boundaries(text, range);
        if range.end <= copied_up_to {
            continue;
        }
        if range.start >= copied_up_to {
            output.push_str(&text[copied_up_to..range.start]);
            output.push_str(marker);
        }
        copied_up_to = range.end;
    }
    output.push_str(&text[copied_up_to..]);
    output
}

fn widen_to_char_boundaries(text: &str, range: Range<usize>) -> Range<usize> {
    let mut start = range.start.min(text.len());
    let mut end = range.end.min(text.len());
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    while !text.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_each_range() {
        let secret = 2..8;
        assert_eq!(replace("a secret b", vec![secret], "*"), "a * b");
    }

    #[test]
    fn merges_overlapping_ranges() {
        assert_eq!(replace("0123456789", vec![5..9, 2..6], "*"), "01*9");
    }

    #[test]
    fn keeps_a_range_inside_another_as_one() {
        assert_eq!(replace("0123456789", vec![2..9, 3..5], "*"), "01*9");
    }

    #[test]
    fn widens_a_range_to_whole_characters() {
        let half_of_e = 2..3;
        assert_eq!(replace("aéb", vec![half_of_e], "*"), "a*b");
    }
}
