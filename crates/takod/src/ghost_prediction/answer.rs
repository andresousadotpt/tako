use tako_redact::REDACTED;
use tako_terminal::visible;

const MAX_LINE: usize = 400;
const FENCE: &str = "```";

pub fn line_of(answer: &str) -> Option<String> {
    let mut lines = answer
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(FENCE));
    let line = lines.next()?;
    let is_one_line = lines.next().is_none();
    let is_short = line.chars().count() <= MAX_LINE;
    let shows_all_of_it = visible(line) == line;
    let is_whole = !line.contains(REDACTED);
    (is_one_line && is_short && shows_all_of_it && is_whole).then(|| line.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_is_taken_with_no_fence_and_no_spaces_around_it() {
        let line = Some("await sleep(backoff(i))".to_string());
        for answer in [
            "await sleep(backoff(i))",
            "\n    await sleep(backoff(i))  \n",
            "```ts\nawait sleep(backoff(i))\n```",
        ] {
            assert_eq!(line_of(answer), line, "{answer:?}");
        }
    }

    #[test]
    fn anything_else_is_dropped() {
        let long = "a".repeat(MAX_LINE + 1);
        let redacted = format!("login({REDACTED})");
        for answer in [
            "",
            "```\n```",
            "one()\ntwo()",
            "Here it is:\n```\none()\n```",
            "a\u{202e}b",
            &long,
            &redacted,
        ] {
            assert_eq!(line_of(answer), None, "{answer:?}");
        }
        assert!(line_of(&long[1..]).is_some());
    }
}
