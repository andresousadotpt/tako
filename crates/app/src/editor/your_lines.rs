use std::collections::HashMap;

use gpui_component::Rope;

use super::disk_edits::DiskEdits;

pub struct YourLines {
    pub before: Rope,
    pub after: Rope,
    pub tako_put_in: Vec<String>,
}

pub fn new_lines(before: &Rope, after: &Rope) -> Vec<String> {
    let (before, after) = (before.to_string(), after.to_string());
    let lines: Vec<&str> = after.lines().collect();
    DiskEdits::between(&before, &after)
        .new_lines()
        .filter_map(|added| lines.get(added))
        .flatten()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

impl YourLines {
    pub fn count(&self) -> u32 {
        let mut not_yours: HashMap<&str, usize> = HashMap::new();
        for line in &self.tako_put_in {
            *not_yours.entry(line.trim()).or_default() += 1;
        }
        let new = new_lines(&self.before, &self.after);
        let yours = new.iter().filter(|line| {
            let left = not_yours.get_mut(line.as_str());
            match left.filter(|left| **left > 0) {
                Some(left) => {
                    *left -= 1;
                    false
                }
                None => true,
            }
        });
        u32::try_from(yours.count()).unwrap_or(u32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(before: &str, after: &str, tako_put_in: &[&str]) -> u32 {
        let lines = YourLines {
            before: Rope::from(before),
            after: Rope::from(after),
            tako_put_in: tako_put_in.iter().map(ToString::to_string).collect(),
        };
        lines.count()
    }

    #[test]
    fn new_and_changed_lines_are_yours() {
        assert_eq!(count("a\nb\n", "a\nB\nc\n\n", &[]), 2);
        assert_eq!(count("a\nb\n", "a\n", &[]), 0);
        assert_eq!(count("", "a", &[]), 1);
    }

    #[test]
    fn a_line_tako_put_in_isnt_yours_until_you_change_it() {
        assert_eq!(count("a\n", "a\n  retry()\n", &["retry()"]), 0);
        assert_eq!(count("a\n", "a\n  retry(3)\n", &["retry()"]), 1);
        assert_eq!(count("a\n", "a\nretry()\nretry()\n", &["retry()"]), 1);
    }
}
