use super::trace::{HopToFind, Map};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    TheOpenHop,
    File(usize),
}

pub fn read(map: &Map, open: &HopToFind, text: &str) -> Option<Typed> {
    let typed = without_marks(text);
    if typed.is_empty() {
        return None;
    }
    let is_named = |hop: &&HopToFind| without_marks(&hop.name) == typed;
    if is_named(&open) {
        return Some(Typed::TheOpenHop);
    }
    let files = || (0..map.files.len()).filter(|file| is_path(&map.files[*file].path, &typed));
    if files().any(|file| file == open.file) {
        return Some(Typed::TheOpenHop);
    }
    let of_a_hop = || map.hops.iter().find(is_named).map(|hop| hop.file);
    files().next().or_else(of_a_hop).map(Typed::File)
}

fn without_marks(text: &str) -> String {
    let text = text.trim().trim_matches('`').trim_end_matches('.');
    let text = text.strip_suffix("()").unwrap_or(text);
    let text = match text.rsplit_once(':') {
        Some((before, line)) if line.parse::<u32>().is_ok() => before,
        _ => text,
    };
    text.to_lowercase()
}

fn is_path(path: &str, typed: &str) -> bool {
    let path = path.to_lowercase();
    let end = path.strip_suffix(typed);
    end.is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

#[cfg(test)]
mod tests {
    use super::super::trace::tests::map;
    use super::*;

    fn read_at(hop: usize, text: &str) -> Option<Typed> {
        let map = map();
        read(&map, &map.hops[hop], text)
    }

    #[test]
    fn a_file_or_a_name_is_an_answer() {
        for text in ["sync/client.ts", " `client.ts:31` ", "Push()", "push"] {
            assert_eq!(read_at(0, text), Some(Typed::TheOpenHop), "{text}");
        }
        assert_eq!(read_at(0, "routes/sync.ts"), Some(Typed::File(2)));
        assert_eq!(read_at(0, "POST /sync"), Some(Typed::File(2)));
    }

    #[test]
    fn the_same_file_name_in_two_repos_counts_for_the_open_hop() {
        assert_eq!(read_at(2, "index.ts"), Some(Typed::TheOpenHop));
        assert_eq!(read_at(0, "index.ts"), Some(Typed::File(1)));
    }

    #[test]
    fn any_other_text_goes_to_the_reader() {
        for text in ["", "What is a route?", "is it client.ts?", "ent.ts", "()"] {
            assert_eq!(read_at(0, text), None, "{text}");
        }
    }
}
