pub const MAX_CHARS: usize = 8_000;
pub const SEARCH_REST: &str =
    "Search with more exact words, or with a lower limit, to see the rest.";

pub fn limit(text: &str, how_to_see_the_rest: &str) -> String {
    let note = format!("\n\n[Cut at {MAX_CHARS} characters. {how_to_see_the_rest}]");
    if text.chars().count() <= MAX_CHARS {
        return text.to_string();
    }
    let room = MAX_CHARS - note.chars().count();
    let kept: String = text.chars().take(room).collect();
    format!("{kept}{note}")
}

pub fn part(text: &str, offset: usize) -> String {
    let total = text.chars().count();
    if offset >= total && total > 0 {
        return format!("[The file has {total} characters. Offset {offset} is past the end.]");
    }
    let rest = total - offset;
    if rest <= MAX_CHARS {
        return text.chars().skip(offset).collect();
    }
    let note = |end: usize| {
        format!(
            "\n\n[Characters {offset} to {end} of {total}. Call read with offset {end} for the rest.]"
        )
    };
    let room = MAX_CHARS - note(total).chars().count();
    let end = offset + room;
    let kept: String = text.chars().skip(offset).take(room).collect();
    format!("{kept}{}", note(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_stays_as_it_is() {
        assert_eq!(limit("three hits", SEARCH_REST), "three hits");
    }

    #[test]
    fn long_text_is_cut_to_8000_characters_with_a_note() {
        let cut = limit(&"é".repeat(20_000), SEARCH_REST);
        assert_eq!(cut.chars().count(), MAX_CHARS);
        assert!(cut.ends_with(&format!("{SEARCH_REST}]")), "{cut}");
    }

    #[test]
    fn a_short_file_comes_whole() {
        assert_eq!(part("# Guide", 0), "# Guide");
    }

    #[test]
    fn a_long_file_comes_in_parts_that_join_up() {
        let text: String = (0..30_000)
            .map(|index| char::from(b'a' + (index % 26) as u8))
            .collect();
        let mut joined = String::new();
        let mut offset = 0;
        loop {
            let piece = part(&text, offset);
            assert!(piece.chars().count() <= MAX_CHARS);
            match piece.rsplit_once("\n\n[Characters ") {
                Some((kept, note)) => {
                    joined.push_str(kept);
                    let next = note.split("offset ").nth(1).unwrap();
                    offset = next.split(' ').next().unwrap().parse().unwrap();
                }
                None => {
                    joined.push_str(&piece);
                    break;
                }
            }
        }
        assert_eq!(joined, text);
    }

    #[test]
    fn an_offset_past_the_end_says_so() {
        assert!(part("# Guide", 50).contains("past the end"));
    }
}
