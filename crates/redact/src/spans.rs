use std::ops::Range;

pub fn merge(text: &str, mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        let range = widen_to_char_boundaries(text, range);
        match merged.last_mut() {
            Some(last) if range.start < last.end => last.end = last.end.max(range.end),
            _ if range.is_empty() => {}
            _ => merged.push(range),
        }
    }
    merged
}

pub fn replace(text: &str, merged: &[Range<usize>], marker: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut copied_up_to = 0;
    for range in merged {
        output.push_str(&text[copied_up_to..range.start]);
        output.push_str(marker);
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

    fn replaced(text: &str, ranges: Vec<Range<usize>>) -> String {
        replace(text, &merge(text, ranges), "*")
    }

    #[test]
    fn replaces_each_range() {
        let secret = 2..8;
        assert_eq!(replaced("a secret b", vec![secret]), "a * b");
    }

    #[test]
    fn merges_overlapping_ranges() {
        assert_eq!(replaced("0123456789", vec![5..9, 2..6]), "01*9");
    }

    #[test]
    fn keeps_a_range_inside_another_as_one() {
        assert_eq!(replaced("0123456789", vec![2..9, 3..5]), "01*9");
    }

    #[test]
    fn widens_a_range_to_whole_characters() {
        let half_of_e = 2..3;
        assert_eq!(replaced("aéb", vec![half_of_e]), "a*b");
    }

    #[test]
    fn ranges_side_by_side_stay_apart() {
        assert_eq!(replaced("0123456789", vec![2..4, 4..6]), "01**6789");
    }
}
