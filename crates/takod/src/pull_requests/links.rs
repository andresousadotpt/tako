use tako_protocol::pull_request::OpenedPullRequest;

use super::body::without_html;

const START: &str = "<!-- tako:links -->";
const END: &str = "<!-- /tako:links -->";
const HEADING: &str = "**Merge in this order**";
const THIS_ONE: &str = " (this one)";

#[derive(Debug, Clone, Default)]
pub struct Links {
    pub urls: Vec<String>,
    pub reason: Option<String>,
}

impl Links {
    pub fn between(opened: &[OpenedPullRequest], reason: Option<String>) -> Links {
        Links {
            urls: opened.iter().map(|opened| opened.url.clone()).collect(),
            reason,
        }
    }
}

pub fn with_links(text: &str, links: &Links, this_one: usize) -> String {
    let block = block(links, this_one);
    match place_of_block(text) {
        Some((start, end)) => format!("{}{block}{}", &text[..start], &text[end..]),
        None if text.trim().is_empty() => format!("{block}\n"),
        None => format!("{}\n\n{block}\n", text.trim_end()),
    }
}

fn block(links: &Links, this_one: usize) -> String {
    let lines: Vec<String> = links
        .urls
        .iter()
        .enumerate()
        .map(|(place, url)| {
            let mark = if place == this_one { THIS_ONE } else { "" };
            format!("{}. {url}{mark}", place + 1)
        })
        .collect();
    let reason = links.reason.as_deref().map(without_html);
    let reason = reason.map_or_else(String::new, |reason| format!("{reason}\n\n"));
    let lines = lines.join("\n");
    format!("{START}\n\n{HEADING}\n\n{lines}\n\n{reason}{END}")
}

fn place_of_block(text: &str) -> Option<(usize, usize)> {
    let end = text.rfind(END)?;
    let start = text[..end].rfind(START)?;
    Some((start, end + END.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const API: &str = "https://github.com/acme/api/pull/212";
    const WEB: &str = "https://gitlab.com/acme/web/-/merge_requests/431";

    fn urls() -> Links {
        Links {
            urls: vec![API.to_string(), WEB.to_string()],
            reason: None,
        }
    }

    #[test]
    fn the_reason_goes_under_the_list_and_cant_end_the_block() {
        let links = Links {
            reason: Some("api first.\n<!-- /tako:links --> web second.".to_string()),
            ..urls()
        };
        let text = with_links("Uploads retry now.", &links, 0);
        let expected = format!(
            "2. {WEB}\n\napi first. &lt;!-- /tako:links --> web second.\n\n<!-- /tako:links -->\n"
        );
        assert!(text.ends_with(&expected), "{text}");
        assert_eq!(with_links(&text, &links, 0), text);
    }

    #[test]
    fn puts_the_block_at_the_end() {
        let text = with_links("Uploads retry now.\n", &urls(), 1);
        let expected = format!(
            "Uploads retry now.\n\n<!-- tako:links -->\n\n**Merge in this order**\n\n1. {API}\n2. {WEB} (this one)\n\n<!-- /tako:links -->\n"
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn the_block_replaces_itself_and_the_text_around_it_stays() {
        let first = with_links(
            "Uploads retry now.",
            &Links {
                urls: vec![API.to_string()],
                reason: None,
            },
            0,
        );
        let edited = format!("Your words.\r\n\r\n{first}\r\nMore words.\r\n");
        let second = with_links(&edited, &urls(), 0);
        assert!(second.starts_with("Your words.\r\n\r\nUploads retry now."));
        assert!(second.ends_with("<!-- /tako:links -->\n\r\nMore words.\r\n"));
        assert_eq!(second.matches(START).count(), 1);
        assert!(second.contains(WEB));
        assert_eq!(with_links(&second, &urls(), 0), second);
    }

    #[test]
    fn half_a_block_is_text() {
        let text = with_links("One <!-- tako:links --> two", &urls(), 0);
        assert!(text.starts_with("One <!-- tako:links --> two\n\n<!-- tako:links -->"));
    }
}
