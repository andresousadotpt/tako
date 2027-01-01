const ESCAPE: char = '\u{1b}';
const BELL: char = '\u{7}';

pub fn plain(text: &str) -> String {
    let lines: Vec<String> = without_escapes(text).split('\n').map(plain_line).collect();
    lines.join("\n")
}

fn plain_line(line: &str) -> String {
    let line = line.trim_end_matches('\r');
    let last_written = line.rsplit('\r').next().unwrap_or_default();
    let is_shown = |char: &char| *char == '\t' || !char.is_control();
    last_written.chars().filter(is_shown).collect()
}

fn without_escapes(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(char) = rest.next() {
        if char != ESCAPE {
            kept.push(char);
            continue;
        }
        match rest.next_if(|next| *next != '\n') {
            Some('[') => while rest.next_if(|next| (' '..='?').contains(next)).is_some() {},
            Some(']' | 'P' | 'X' | '^' | '_') => {
                skip_a_string(&mut rest);
                continue;
            }
            _ => continue,
        }
        rest.next_if(|next| ('@'..='~').contains(next));
    }
    kept
}

fn skip_a_string(rest: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while let Some(char) = rest.next_if(|next| *next != '\n') {
        if char == BELL {
            return;
        }
        if char == ESCAPE {
            rest.next_if_eq(&'\\');
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_links_and_progress_bars_go() {
        let output = "\u{1b}[31mfailed\u{1b}[0m\n10%\r100%\r\n\u{1b}]8;;https://example.com\u{7}a link\u{1b}]8;;\u{1b}\\\n";
        assert_eq!(plain(output), "failed\n100%\na link\n");
    }
}
