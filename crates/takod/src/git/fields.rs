use super::{GitError, shown_command};

pub struct Fields<'a> {
    left: &'a [u8],
}

impl<'a> Fields<'a> {
    pub fn new(printed: &'a [u8]) -> Fields<'a> {
        Fields { left: printed }
    }
}

impl Iterator for Fields<'_> {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        if self.left.is_empty() {
            return None;
        }
        let end = self.left.iter().position(|byte| *byte == 0);
        let field = &self.left[..end.unwrap_or(self.left.len())];
        self.left = end.map_or(&[], |end| &self.left[end + 1..]);
        Some(String::from_utf8_lossy(field).into_owned())
    }
}

pub fn joined<'a>(fields: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    fields
        .into_iter()
        .flat_map(|field| field.bytes().chain([0]))
        .collect()
}

pub fn unreadable(args: &[&str]) -> GitError {
    GitError::Failed {
        command: shown_command(args),
        exit: Some(0),
        output: "git printed something tako can't read".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_at_each_nul_and_keeps_newlines_and_empty_fields() {
        let fields: Vec<String> = Fields::new(b"a\nb\0\0c\0").collect();
        assert_eq!(fields, ["a\nb", "", "c"]);
        assert_eq!(Fields::new(b"").count(), 0);
    }

    #[test]
    fn joins_what_it_splits() {
        let printed = joined(["a\nb", "c"]);
        assert_eq!(printed, b"a\nb\0c\0");
    }
}
