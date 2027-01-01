pub const MAX_CHARS: usize = 8_000;

pub struct Listing<'a> {
    pub tool: &'a str,
    pub above: &'a str,
    pub between: &'a str,
    pub below: &'a str,
}

impl Listing<'_> {
    pub fn page(&self, entries: &[String], offset: usize) -> String {
        let total = entries.len();
        if offset > 0 && offset >= total {
            return format!("[Offset {offset} is past the end of the {total} results.]");
        }
        let longest_note = self.left_out(total, total);
        let room = MAX_CHARS - longest_note.chars().count();
        let shown = self.how_many_fit(&entries[offset..], room).max(1);
        let end = total.min(offset + shown);
        let listed = entries[offset..end].join(self.between);
        let page = format!("{}{listed}{}", self.above, self.below);
        let kept: String = page.chars().take(room).collect();
        match total - end {
            0 => kept,
            more => format!("{kept}{}", self.left_out(more, end)),
        }
    }

    fn how_many_fit(&self, entries: &[String], room: usize) -> usize {
        let mut used = self.above.chars().count() + self.below.chars().count();
        let fits = |entry: &&String| {
            used += entry.chars().count() + self.between.chars().count();
            used <= room
        };
        entries.iter().take_while(fits).count()
    }

    fn left_out(&self, more: usize, next: usize) -> String {
        let tool = self.tool;
        format!(
            "\n\n[{more} more left out. Call {tool} again with offset {next} for the next ones.]"
        )
    }
}

#[derive(Default)]
pub struct Around<'a> {
    pub tool: &'a str,
    pub above: &'a str,
    pub below: &'a str,
}

pub fn part(text: &str, offset: usize, around: &Around) -> String {
    let Around { tool, above, below } = around;
    let most = MAX_CHARS - above.chars().count() - below.chars().count();
    let total = text.chars().count();
    if offset >= total && total > 0 {
        return format!("[The file has {total} characters. Offset {offset} is past the end.]");
    }
    let rest = total - offset;
    if rest <= most {
        let kept: String = text.chars().skip(offset).collect();
        return format!("{above}{kept}{below}");
    }
    let note = |end: usize| {
        format!(
            "\n\n[Characters {offset} to {end} of {total}. Call {tool} with offset {end} for the rest.]"
        )
    };
    let room = most - note(total).chars().count();
    let end = offset + room;
    let kept: String = text.chars().skip(offset).take(room).collect();
    format!("{above}{kept}{below}{}", note(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HITS: Listing = Listing {
        tool: "search",
        above: "Found:\n",
        between: "\n\n",
        below: "\n\nStill indexing.",
    };

    #[test]
    fn a_short_list_comes_whole() {
        let hits = ["one".to_string(), "two".to_string()];
        assert_eq!(HITS.page(&hits, 0), "Found:\none\n\ntwo\n\nStill indexing.");
    }

    #[test]
    fn a_long_list_comes_in_pages_of_whole_entries_that_join_up() {
        let hits: Vec<String> = (0..60).map(|hit| format!("{hit:0>400}")).collect();
        let mut seen = Vec::new();
        while seen.len() < hits.len() {
            let page = HITS.page(&hits, seen.len());
            assert!(page.chars().count() <= MAX_CHARS);
            seen.extend(hits.iter().filter(|hit| page.contains(*hit)).cloned());
            let left = hits.len() - seen.len();
            let note = format!(
                "[{left} more left out. Call search again with offset {}",
                seen.len()
            );
            assert_eq!(page.contains(&note), left > 0, "{page}");
        }
        assert_eq!(seen, hits);
    }

    #[test]
    fn one_huge_entry_is_cut_and_the_next_one_still_comes() {
        let hits = ["é".repeat(20_000), "two".to_string()];
        let page = HITS.page(&hits, 0);
        assert!(page.chars().count() <= MAX_CHARS);
        assert!(page.contains("[1 more left out. Call search again with offset 1 "));
        assert!(HITS.page(&hits, 1).contains("two"));
    }

    #[test]
    fn an_offset_past_the_last_entry_says_so() {
        assert!(HITS.page(&["one".to_string()], 3).contains("past the end"));
    }

    #[test]
    fn a_short_file_comes_whole() {
        assert_eq!(part("# Guide", 0, &Around::default()), "# Guide");
    }

    #[test]
    fn a_long_file_comes_in_parts_that_join_up() {
        let text: String = (0..30_000)
            .map(|index| char::from(b'a' + (index % 26) as u8))
            .collect();
        let mut joined = String::new();
        let mut offset = 0;
        loop {
            let piece = part(&text, offset, &Around::default());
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
        assert!(part("# Guide", 50, &Around::default()).contains("past the end"));
    }
}
