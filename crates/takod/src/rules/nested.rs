use super::shell::LOOSE_BREAKS;

const MAX_DEPTH: usize = 8;
const GLUE: char = '_';

pub fn layers(line: &str) -> Vec<String> {
    let mut layers = Vec::new();
    let mut waiting = vec![line.to_string()];
    for _ in 0..MAX_DEPTH {
        let mut inner = Vec::new();
        for text in waiting {
            layers.push(glue_groups(&text, &mut inner));
        }
        waiting = inner;
    }
    layers
}

fn glue_groups(text: &str, inner: &mut Vec<String>) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut glued = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(&character) = characters.get(index) {
        index += 1;
        let next = characters.get(index).copied();
        if character == '\\' {
            glued.extend(next.map(|escaped| if escaped == ' ' { GLUE } else { escaped }));
            index += 1;
        } else if character == '$' && next == Some('(') {
            glued.push(GLUE);
        } else if let Some(close) = closer(character) {
            let end = end_of_group(&characters, index, close);
            let content = &characters[index..end];
            if content.iter().copied().any(is_break) {
                glued.extend(content.iter().map(|&inside| glued_character(inside)));
                inner.push(content.iter().collect());
            } else {
                glued.extend(content);
            }
            index = end + 1;
        } else {
            glued.push(character);
        }
    }
    glued
}

fn closer(open: char) -> Option<char> {
    match open {
        '\'' | '"' | '`' => Some(open),
        '(' => Some(')'),
        _ => None,
    }
}

fn is_break(character: char) -> bool {
    character.is_whitespace() || LOOSE_BREAKS.contains(character)
}

fn glued_character(character: char) -> char {
    if is_break(character) { GLUE } else { character }
}

fn end_of_group(characters: &[char], start: usize, close: char) -> usize {
    let mut closers = vec![close];
    let mut index = start;
    while let (Some(&character), Some(&wanted)) = (characters.get(index), closers.last()) {
        if character == wanted {
            closers.pop();
            if closers.is_empty() {
                return index;
            }
        } else if wanted != '\'' {
            if character == '\\' {
                index += 1;
            } else if opens_inside(wanted, character, characters[index - 1]) {
                closers.extend(closer(character));
            }
        }
        index += 1;
    }
    characters.len()
}

fn opens_inside(around: char, character: char, before: char) -> bool {
    around != '"' || character == '`' || (character == '(' && before == '$')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_with_spaces_becomes_one_word_and_its_own_layer() {
        assert_eq!(
            layers("git -C \"my repo\" push"),
            ["git -C my_repo push", "my repo"]
        );
        assert_eq!(
            layers("a $(b \"c )d\" e) f"),
            ["a _b__c__d__e f", "b c__d e", "c )d"]
        );
        assert_eq!(layers("a 'b' c\\ d"), ["a b c_d"]);
    }

    #[test]
    fn a_group_that_never_closes_ends_with_the_line() {
        assert_eq!(layers("a \"b c"), ["a b_c", "b c"]);
        assert_eq!(layers("a \\"), ["a "]);
        assert_eq!(layers("\"a \\"), ["a__", "a "]);
    }

    #[test]
    fn stops_after_a_few_levels() {
        let deep = "( ".repeat(100_000);
        assert_eq!(layers(&deep).len(), MAX_DEPTH);
    }
}
