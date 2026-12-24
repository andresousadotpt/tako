use icu_properties::CodePointSetData;
use icu_properties::props::DefaultIgnorableCodePoint;

use crate::emoji::is_part_of_an_emoji;

const NAME_CHARACTERS: usize = 100;
const FIRST_CONTROL_PICTURE: u32 = 0x2400;
const DELETE: char = '\u{7f}';
const DELETE_PICTURE: char = '\u{2421}';
const LINE_SEPARATOR: char = '\u{2028}';
const PARAGRAPH_SEPARATOR: char = '\u{2029}';

pub fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|character| !character.is_control() && !changes_text_direction(*character))
        .take(NAME_CHARACTERS)
        .collect()
}

fn changes_text_direction(character: char) -> bool {
    matches!(
        character,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

pub fn visible(line: &str) -> String {
    let mut shown = String::new();
    for char in visible_chars(line) {
        char.push_to(&mut shown);
    }
    shown
}

pub fn visible_lines(text: &str) -> String {
    let lines: Vec<String> = text.split('\n').map(visible).collect();
    lines.join("\n")
}

pub fn visible_chars(line: &str) -> impl Iterator<Item = VisibleChar> {
    let line: Vec<char> = line.chars().collect();
    (0..line.len()).map(move |place| visible_char(&line, place))
}

pub enum VisibleChar {
    AsItIs(char),
    CodePoint(char),
}

impl VisibleChar {
    pub fn push_to(&self, text: &mut String) {
        match self {
            VisibleChar::AsItIs(char) => text.push(*char),
            VisibleChar::CodePoint(char) => {
                text.push_str(&format!("<U+{:04X}>", u32::from(*char)));
            }
        }
    }
}

fn visible_char(line: &[char], place: usize) -> VisibleChar {
    let char = line[place];
    if char == '\t' {
        VisibleChar::AsItIs(char)
    } else if char.is_ascii_control() {
        VisibleChar::AsItIs(control_picture(char))
    } else if char.is_control() || (is_hidden(char) && !is_part_of_an_emoji(line, place)) {
        VisibleChar::CodePoint(char)
    } else {
        VisibleChar::AsItIs(char)
    }
}

fn control_picture(control: char) -> char {
    if control == DELETE {
        return DELETE_PICTURE;
    }
    char::from_u32(FIRST_CONTROL_PICTURE + u32::from(control))
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn is_hidden(char: char) -> bool {
    matches!(char, LINE_SEPARATOR | PARAGRAPH_SEPARATOR)
        || CodePointSetData::new::<DefaultIgnorableCodePoint>().contains(char)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_loses_control_characters_and_what_is_too_long() {
        assert_eq!(clean_name("npm\u{1b}[31m run\n dev"), "npm[31m run dev");
        assert_eq!(clean_name("a\u{202e}b\u{61c}"), "ab");
        assert_eq!(clean_name(&"é".repeat(200)), "é".repeat(100));
    }

    #[test]
    fn each_kind_of_hidden_character_shows() {
        for (hidden, shown) in [
            ("a\u{1b}[2K", "a\u{241b}[2K"),
            ("a\u{7f}b", "a\u{2421}b"),
            ("a\u{85}b", "a<U+0085>b"),
            ("a\u{ad}b", "a<U+00AD>b"),
            ("a\u{61c}b", "a<U+061C>b"),
            ("a\u{200b}b", "a<U+200B>b"),
            ("a\u{2028}b", "a<U+2028>b"),
            ("a\u{202e}b", "a<U+202E>b"),
            ("a\u{2066}b", "a<U+2066>b"),
            ("a\u{feff}b", "a<U+FEFF>b"),
            ("a\u{e0041}b", "a<U+E0041>b"),
            ("a\u{34f}b", "a<U+034F>b"),
            ("a\u{115f}b", "a<U+115F>b"),
            ("a\u{1160}b", "a<U+1160>b"),
            ("a\u{17b4}b", "a<U+17B4>b"),
            ("a\u{17b5}b", "a<U+17B5>b"),
            ("a\u{180b}b", "a<U+180B>b"),
            ("a\u{180e}b", "a<U+180E>b"),
            ("a\u{180f}b", "a<U+180F>b"),
            ("a\u{3164}b", "a<U+3164>b"),
            ("a\u{fe00}b", "a<U+FE00>b"),
            ("a\u{fe0f}b", "a<U+FE0F>b"),
            ("a\u{ffa0}b", "a<U+FFA0>b"),
            ("a\u{fff0}b", "a<U+FFF0>b"),
            ("a\u{1bca0}b", "a<U+1BCA0>b"),
            ("a\u{1d173}b", "a<U+1D173>b"),
            ("a\u{e0100}b", "a<U+E0100>b"),
            ("a\u{e01ef}b", "a<U+E01EF>b"),
        ] {
            assert_eq!(visible(hidden), shown);
        }
    }

    #[test]
    fn a_text_of_many_lines_keeps_its_line_breaks() {
        assert_eq!(visible_lines("a\u{200b}\n\nb\n"), "a<U+200B>\n\nb\n");
        assert_eq!(visible("a\nb"), "a\u{240a}b");
    }

    #[test]
    fn text_you_can_see_stays_as_it_is() {
        let text = "é 字 한 😀 e\u{301}\ttab";
        assert_eq!(visible(text), text);
    }

    #[test]
    fn an_emoji_of_several_characters_stays_as_it_is() {
        for emoji in [
            "❤\u{fe0f}",
            "1\u{fe0f}\u{20e3}#\u{fe0f}\u{20e3}",
            "👨\u{200d}👩\u{200d}👧\u{200d}👦",
            "👩🏽\u{200d}🚀",
            "🏳\u{fe0f}\u{200d}🌈",
            "👁\u{fe0f}\u{200d}🗨\u{fe0f}",
            "🇵🇹👍🏽",
        ] {
            let line = format!("git commit -m '{emoji} done'");
            assert_eq!(visible(&line), line);
        }
    }

    #[test]
    fn a_character_of_an_emoji_shows_anywhere_else() {
        for (hidden, shown) in [
            ("\u{fe0f}a", "<U+FE0F>a"),
            ("1\u{fe0f}2", "1<U+FE0F>2"),
            ("a\u{fe0f}\u{20e3}", "a<U+FE0F>\u{20e3}"),
            ("❤\u{fe0e}", "❤<U+FE0E>"),
            ("❤\u{fe0f}\u{fe0f}", "❤<U+FE0F><U+FE0F>"),
            ("❤\u{fe0f}\u{e0101}", "❤<U+FE0F><U+E0101>"),
            ("👨\u{200d}", "👨<U+200D>"),
            ("\u{200d}👨", "<U+200D>👨"),
            ("👨\u{200d}a", "👨<U+200D>a"),
            ("a\u{200d}👨", "a<U+200D>👨"),
            ("1\u{200d}2", "1<U+200D>2"),
            ("a\u{fe0f}\u{200d}👨", "a<U+FE0F><U+200D>👨"),
            ("👨\u{200d}\u{200d}👩", "👨<U+200D><U+200D>👩"),
        ] {
            assert_eq!(visible(hidden), shown);
        }
    }
}
