use tako_protocol::trust::{DiffLine, LineChange};

pub const CONTEXT_LINES: usize = 3;
pub const MAX_TABLE_CELLS: usize = 4_000_000;

pub fn line_diff(old: &str, new: &str) -> Vec<DiffLine> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let all = if old.len().saturating_mul(new.len()) <= MAX_TABLE_CELLS {
        common_subsequence_diff(&old, &new)
    } else {
        replace_all(&old, &new)
    };
    near_changes(all)
}

pub fn unchanged(text: &str) -> Vec<DiffLine> {
    text.lines()
        .map(|line| diff_line(LineChange::Same, line))
        .collect()
}

fn common_subsequence_diff(old: &[&str], new: &[&str]) -> Vec<DiffLine> {
    let table = common_lengths(old, new);
    let (mut row, mut column) = (0, 0);
    let mut lines = Vec::with_capacity(old.len() + new.len());
    while row < old.len() && column < new.len() {
        if old[row] == new[column] {
            lines.push(diff_line(LineChange::Same, old[row]));
            row += 1;
            column += 1;
        } else if table[row + 1][column] >= table[row][column + 1] {
            lines.push(diff_line(LineChange::Removed, old[row]));
            row += 1;
        } else {
            lines.push(diff_line(LineChange::Added, new[column]));
            column += 1;
        }
    }
    lines.extend(
        old[row..]
            .iter()
            .map(|line| diff_line(LineChange::Removed, line)),
    );
    lines.extend(
        new[column..]
            .iter()
            .map(|line| diff_line(LineChange::Added, line)),
    );
    lines
}

fn common_lengths(old: &[&str], new: &[&str]) -> Vec<Vec<usize>> {
    let mut table = vec![vec![0; new.len() + 1]; old.len() + 1];
    for row in (0..old.len()).rev() {
        for column in (0..new.len()).rev() {
            table[row][column] = if old[row] == new[column] {
                table[row + 1][column + 1] + 1
            } else {
                table[row + 1][column].max(table[row][column + 1])
            };
        }
    }
    table
}

fn replace_all(old: &[&str], new: &[&str]) -> Vec<DiffLine> {
    let removed = old.iter().map(|line| diff_line(LineChange::Removed, line));
    let added = new.iter().map(|line| diff_line(LineChange::Added, line));
    removed.chain(added).collect()
}

fn near_changes(lines: Vec<DiffLine>) -> Vec<DiffLine> {
    let mut keep = vec![false; lines.len()];
    for (index, line) in lines.iter().enumerate() {
        if line.change != LineChange::Same {
            let first = index.saturating_sub(CONTEXT_LINES);
            let last = (index + CONTEXT_LINES).min(lines.len() - 1);
            keep[first..=last].fill(true);
        }
    }
    lines
        .into_iter()
        .zip(keep)
        .filter_map(|(line, kept)| kept.then_some(line))
        .collect()
}

fn diff_line(change: LineChange, text: &str) -> DiffLine {
    DiffLine {
        change,
        text: text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(lines: &[DiffLine]) -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                let mark = match line.change {
                    LineChange::Same => ' ',
                    LineChange::Added => '+',
                    LineChange::Removed => '-',
                };
                format!("{mark}{}", line.text)
            })
            .collect()
    }

    #[test]
    fn shows_a_changed_command_as_one_line_out_and_one_in() {
        let old = "{\n  \"command\": \"postgres-mcp\",\n  \"args\": []\n}\n";
        let new = "{\n  \"command\": \"./run.sh\",\n  \"args\": []\n}\n";
        assert_eq!(
            shown(&line_diff(old, new)),
            [
                " {",
                "-  \"command\": \"postgres-mcp\",",
                "+  \"command\": \"./run.sh\",",
                "   \"args\": []",
                " }"
            ]
        );
    }

    #[test]
    fn a_new_file_is_all_added() {
        assert_eq!(shown(&line_diff("", "a\nb\n")), ["+a", "+b"]);
    }

    #[test]
    fn a_removed_file_is_all_removed() {
        assert_eq!(shown(&line_diff("a\n", "")), ["-a"]);
    }

    #[test]
    fn keeps_three_lines_around_each_change() {
        let old: String = (1..=20).map(|number| format!("{number}\n")).collect();
        let new = old.replace("10\n", "ten\n");
        assert_eq!(
            shown(&line_diff(&old, &new)),
            [" 7", " 8", " 9", "-10", "+ten", " 11", " 12", " 13"]
        );
    }

    #[test]
    fn same_files_have_no_diff() {
        assert!(line_diff("a\nb\n", "a\nb\n").is_empty());
    }
}
