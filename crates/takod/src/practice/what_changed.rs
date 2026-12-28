use imara_diff::{Algorithm, Diff, InternedInput};

use super::source_lines::Lines;

const LINES_AROUND: usize = 1;

pub fn what_changed(old: &str, lines: Lines, new: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let mut input: InternedInput<&str> = InternedInput::default();
    input.update_before(old_lines.iter().copied());
    input.update_after(new_lines.iter().copied());
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    let (from, to) = (lines.from - 1, lines.to);
    let mut shown = Vec::new();
    for hunk in diff.hunks() {
        let before = hunk.before.start as usize..hunk.before.end as usize;
        let after = hunk.after.start as usize..hunk.after.end as usize;
        if before.start > to || before.end < from {
            continue;
        }
        let above = before.start.saturating_sub(LINES_AROUND)..before.start;
        let below = before.end..(before.end + LINES_AROUND).min(old_lines.len());
        shown.extend(marked(' ', &old_lines[above]));
        shown.extend(marked('-', &old_lines[before]));
        shown.extend(marked('+', &new_lines[after]));
        shown.extend(marked(' ', &old_lines[below]));
    }
    shown.join("\n")
}

fn marked(mark: char, lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| format!("{mark}{line}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lines_of_the_item_show() {
        let old = "use a\n\nfn push() {\n  while (true) {\n    send()\n  }\n}\n\nfn end() {}\n";
        let new =
            "use b\n\nfn push() {\n  while (tries < 5) {\n    send()\n  }\n}\n\nfn end() {}\n";
        assert_eq!(
            what_changed(old, "3-7".parse().unwrap(), new),
            " fn push() {\n-  while (true) {\n+  while (tries < 5) {\n     send()"
        );
        assert_eq!(what_changed(old, "3-7".parse().unwrap(), old), "");
    }
}
