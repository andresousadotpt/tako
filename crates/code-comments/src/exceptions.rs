use serde::Deserialize;

pub const FILE: &str = "crates/code-comments/exceptions.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exceptions {
    #[serde(default, rename = "comment")]
    pub comments: Vec<ApprovedComment>,
    #[serde(default, rename = "not-our-file")]
    pub not_our_files: Vec<NotOurFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ApprovedComment {
    pub path: String,
    pub text: String,
    reason: String,
    approved_by: String,
    approved_on: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotOurFile {
    pub path: String,
    reason: String,
}

impl Exceptions {
    pub fn read(source: &str) -> Result<Exceptions, String> {
        let exceptions: Exceptions =
            toml::from_str(source).map_err(|error| format!("{FILE}: {error}"))?;
        match exceptions.path_with_an_empty_field() {
            Some(path) => Err(format!("{FILE}: the entry for {path} has an empty field.")),
            None => Ok(exceptions),
        }
    }

    pub fn says_ours(&self, path: &str) -> bool {
        self.not_our_files.iter().all(|entry| entry.path != path)
    }

    fn path_with_an_empty_field(&self) -> Option<&str> {
        let comments = self.comments.iter().map(|entry| {
            let fields = vec![
                &entry.text,
                &entry.reason,
                &entry.approved_by,
                &entry.approved_on,
            ];
            (&entry.path, fields)
        });
        let files = self
            .not_our_files
            .iter()
            .map(|entry| (&entry.path, vec![&entry.reason]));
        comments
            .chain(files)
            .find(|(_, fields)| fields.iter().any(|field| field.trim().is_empty()))
            .map(|(path, _)| path.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPROVED: &str = r##"
[[comment]]
path = "a.sh"
text = "# one"
reason = "A tool reads it."
approved-by = "someone"
approved-on = "2026-12-23"
"##;

    #[test]
    fn an_entry_with_every_field_is_read() {
        let exceptions = Exceptions::read(APPROVED).unwrap();
        assert_eq!(exceptions.comments[0].text, "# one");
    }

    #[test]
    fn an_entry_without_an_approver_fails() {
        let missing = APPROVED.replace("approved-by = \"someone\"\n", "");
        assert!(
            Exceptions::read(&missing)
                .unwrap_err()
                .contains("approved-by")
        );
        let empty = APPROVED.replace("someone", " ");
        assert!(Exceptions::read(&empty).unwrap_err().contains("a.sh"));
    }
}
