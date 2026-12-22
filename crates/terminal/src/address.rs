use std::fmt::Write;
use std::ops::Range;
use std::str;

use url::Url;

const LINK_STARTS: [&str; 3] = ["https://", "http://", "mailto:"];
const PUNCTUATION_AFTER_A_LINK: [char; 6] = ['.', ',', ';', ':', '!', '?'];
const LINK_BOUNDARIES: [char; 13] = [
    '"', '\'', '`', '<', '>', '(', ')', '[', ']', '{', '}', '|', '│',
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Address {
    pub(crate) text: String,
    pub(crate) opens: bool,
}

pub(crate) fn read_address(bytes: &[u8]) -> Address {
    let address_to_open = str::from_utf8(bytes).ok().and_then(address_to_open);
    let opens = address_to_open.is_some();
    Address {
        text: address_to_open.unwrap_or_else(|| in_plain_characters(bytes)),
        opens,
    }
}

pub fn address_to_open(address: &str) -> Option<String> {
    if address.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(address).ok()?;
    let url = match url.scheme() {
        "https" | "http" => without_user_name(url)?,
        "mailto" if !url.path().is_empty() => url,
        _ => return None,
    };
    Some(in_plain_characters(url.as_str().as_bytes()))
}

fn without_user_name(mut url: Url) -> Option<Url> {
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    Some(url)
}

fn in_plain_characters(bytes: &[u8]) -> String {
    let mut plain = String::with_capacity(bytes.len());
    for byte in bytes {
        if byte.is_ascii_graphic() {
            plain.push(char::from(*byte));
        } else {
            let _ = write!(plain, "%{byte:02X}");
        }
    }
    plain
}

pub(crate) fn can_be_in_a_link(character: char) -> bool {
    !character.is_whitespace() && !character.is_control() && !LINK_BOUNDARIES.contains(&character)
}

pub(crate) fn find_address(word: &str) -> Option<Range<usize>> {
    let start = LINK_STARTS
        .iter()
        .filter_map(|start| word.find(start))
        .min()?;
    let address = word[start..].trim_end_matches(PUNCTUATION_AFTER_A_LINK);
    Some(start..start + address.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opens(address: &str) -> Option<String> {
        let address = read_address(address.as_bytes());
        address.opens.then_some(address.text)
    }

    fn shows(address: &str) -> String {
        read_address(address.as_bytes()).text
    }

    #[test]
    fn only_web_and_mail_addresses_open() {
        for (address, opened) in [
            ("https://example.com/a", "https://example.com/a"),
            ("HTTP://example.com/a?b=c", "http://example.com/a?b=c"),
            ("http://localhost:3000", "http://localhost:3000/"),
            ("mailto:me@example.com", "mailto:me@example.com"),
        ] {
            assert_eq!(opens(address).as_deref(), Some(opened));
        }
        for address in [
            "file:///etc/passwd",
            "ssh://example.com",
            "javascript:alert(1)",
            "https://",
            "mailto:",
            "https://example.com/\u{1b}[2J",
            "https://exam\nple.com",
            "tako://open",
            "/Applications/Example.app",
        ] {
            assert_eq!(opens(address), None, "{address}");
        }
    }

    #[test]
    fn a_site_name_with_other_letters_shows_its_real_form() {
        assert_eq!(
            opens("https://\u{430}pple.com/").as_deref(),
            Some("https://xn--pple-43d.com/")
        );
        assert_eq!(
            opens("https://bücher.example/ü").as_deref(),
            Some("https://xn--bcher-kva.example/%C3%BC")
        );
    }

    #[test]
    fn a_user_name_cant_look_like_the_site() {
        assert_eq!(
            opens("https://bank.example:pay@example.com/login").as_deref(),
            Some("https://example.com/login")
        );
        assert_eq!(
            opens("https:\\\\bank.example\\@example.com").as_deref(),
            Some("https://bank.example/@example.com")
        );
    }

    #[test]
    fn hidden_characters_never_show_as_they_are() {
        for address in [
            "https://example.com/\u{202e}gpj.exe",
            "https://example.com/a b\u{200b}c",
            "mailto:me@example.com?subject=\u{2066}a b",
            "file:///tmp/\u{202e}gpj.app",
            "file:///tmp/a\u{1b}[2Jb",
            "note\u{200f}\ttext",
        ] {
            let shown = shows(address);
            assert!(shown.bytes().all(|byte| byte.is_ascii_graphic()), "{shown}");
        }
        assert_eq!(
            shows("file:///tmp/\u{202e}gpj.app"),
            "file:///tmp/%E2%80%AEgpj.app"
        );
        assert!(!read_address(b"https://example.com/\xff").opens);
    }

    #[test]
    fn an_address_in_text_ends_before_its_punctuation() {
        let found = |word: &'static str| find_address(word).map(|range| &word[range]);
        assert_eq!(
            found("https://example.com/a."),
            Some("https://example.com/a")
        );
        assert_eq!(
            found("url=http://localhost:3000/"),
            Some("http://localhost:3000/")
        );
        assert_eq!(found("example.com"), None);
        assert_eq!(found("file:///tmp"), None);
    }
}
