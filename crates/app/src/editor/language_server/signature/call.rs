use gpui_component::Rope;
use tako_protocol::name_match::{is_part_of_a_word, word_before};

const FAR_ENOUGH: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    pub name: usize,
    commas: usize,
}

pub fn call_at(text: &Rope, caret: usize) -> Option<Call> {
    let letters = text.chars_at(caret).reversed().take(FAR_ENOUGH);
    let mut before: Vec<char> = letters.collect();
    before.reverse();
    let length: usize = before.iter().map(|letter| letter.len_utf8()).sum();
    let found = call_in(&before)?;
    Some(Call {
        name: caret - length + found.name,
        ..found
    })
}

fn call_in(before: &[char]) -> Option<Call> {
    let (mut depth, mut commas, mut at) = (0_usize, 0, before.len());
    while at > 0 {
        at -= 1;
        match before[at] {
            ')' | ']' | '}' => depth += 1,
            '(' if depth == 0 => {
                let called: String = before[..at].iter().collect();
                return Some(Call {
                    name: start_of_the_name(&called),
                    commas,
                });
            }
            '[' | '{' if depth == 0 => commas = 0,
            '(' | '[' | '{' => depth -= 1,
            ',' if depth == 0 => commas += 1,
            quote @ ('"' | '\'' | '`') => at = start_of_the_quote(before, at, quote),
            _ => {}
        }
    }
    None
}

fn start_of_the_quote(before: &[char], end: usize, quote: char) -> usize {
    let line = before[..end].iter().rev();
    let on_the_line = line.take_while(|letter| **letter != '\n');
    let length = on_the_line.clone().position(|letter| *letter == quote);
    length.map_or(end, |length| end - length - 1)
}

fn start_of_the_name(called: &str) -> usize {
    let name = without_types(called).trim_end_matches('!');
    name.len() - word_before(name).len()
}

fn without_types(called: &str) -> &str {
    if !called.ends_with('>') {
        return called;
    }
    let mut depth = 0_usize;
    for (at, letter) in called.char_indices().rev() {
        match letter {
            '>' => depth += 1,
            '<' if depth == 1 => return called[..at].trim_end_matches("::"),
            '<' => depth -= 1,
            '\n' => break,
            _ if !(is_part_of_a_word(letter) || " ,:[]&'".contains(letter)) => break,
            _ => {}
        }
    }
    called
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(before: &str) -> Option<(&str, usize)> {
        let found = call_at(&Rope::from(before), before.len())?;
        let name = before[found.name..].split(['(', '<', '!', ':']).next();
        Some((name.unwrap(), found.commas))
    }

    #[test]
    fn the_call_around_your_caret_has_a_name_and_a_count_of_commas() {
        for (before, expected) in [
            ("await withRetry(", ("withRetry", 0)),
            ("await withRetry(() => push(batch), ", ("withRetry", 1)),
            ("await withRetry(() => push(ba", ("push", 0)),
            ("this.add([1, 2], {a: 1, b: 2}, ", ("add", 2)),
            ("request('/a(,b', { method, ", ("request", 1)),
            ("load<Map<K, V>>(a, ", ("load", 1)),
            ("collect::<Vec<u8>>(", ("collect", 0)),
            ("println!(\"{}\", ", ("println", 1)),
            ("é(\n  a,\n", ("é", 1)),
        ] {
            assert_eq!(call(before), Some(expected), "{before}");
        }
    }

    #[test]
    fn there_is_no_call_outside_parentheses() {
        for before in ["", "await ", "push(batch)", "push(batch);\n"] {
            assert_eq!(call(before), None, "{before}");
        }
    }

    #[test]
    fn a_long_text_is_read_only_near_your_caret() {
        let far = format!("push({}", "a ".repeat(FAR_ENOUGH));
        assert_eq!(call(&far), None);
        let near = format!("{}é push(a", "é ".repeat(FAR_ENOUGH));
        assert_eq!(call(&near), Some(("push", 0)));
    }
}
