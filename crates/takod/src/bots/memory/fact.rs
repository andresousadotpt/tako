use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tako_protocol::storage::FileError;

use crate::yaml::{self, file_error, split_frontmatter};

const NO_FIELDS: &str = "The fact has no fields. It starts with a line of ---.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactType {
    Preference,
    Project,
    Howto,
    Answer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Chat,
    Answer,
    Outside,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fields {
    #[serde(rename = "type")]
    pub fact_type: FactType,
    pub description: String,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub created: String,
    pub last_used: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub fields: Fields,
    pub text: String,
}

impl Fact {
    pub fn read(path: &Path, text: &str) -> Result<Fact, FileError> {
        let split = split_frontmatter(text).map_err(|error| file_error(path, error.to_string()))?;
        let fields = split.yaml.ok_or_else(|| file_error(path, NO_FIELDS))?;
        Ok(Fact {
            fields: yaml::parse(path, fields)?,
            text: split.body.trim().to_string(),
        })
    }

    pub fn as_file(&self) -> io::Result<String> {
        let fields = serde_saphyr::to_string(&self.fields).map_err(io::Error::other)?;
        Ok(format!("---\n{fields}---\n\n{}\n", self.text.trim()))
    }

    pub fn says_the_same_as(&self, other: &Fact) -> bool {
        let mut fields = self.fields.clone();
        fields.last_used.clone_from(&other.fields.last_used);
        fields == other.fields && self.text == other.text
    }

    pub fn is_about_the_same_as(&self, description: &str) -> bool {
        let plain = |text: &str| text.trim().trim_end_matches('.').to_lowercase();
        plain(&self.fields.description) == plain(description)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const EMAILS: &str = "---\ntype: preference\ndescription: Which emails need an answer\nsource: chat\ncreated: 2026-12-15\nlast_used: 2026-12-16\n---\n\nOnly emails from people, not newsletters, need an answer.\n";

    pub fn fact(description: &str, last_used: &str) -> Fact {
        Fact {
            fields: Fields {
                fact_type: FactType::Preference,
                description: description.to_string(),
                source: Source::Chat,
                from: None,
                created: "2026-12-15".to_string(),
                last_used: last_used.to_string(),
                replaces: None,
                removes: None,
                stale: None,
            },
            text: format!("The text of {description}."),
        }
    }

    #[test]
    fn a_fact_that_you_wrote_reads_and_writes_the_same() {
        let read = Fact::read(Path::new("emails.md"), EMAILS).unwrap();
        assert_eq!(read.fields.fact_type, FactType::Preference);
        assert_eq!(read.fields.source, Source::Chat);
        assert_eq!(
            read.text,
            "Only emails from people, not newsletters, need an answer."
        );
        let written = read.as_file().unwrap();
        assert_eq!(Fact::read(Path::new("emails.md"), &written).unwrap(), read);
    }

    #[test]
    fn a_description_cant_add_a_field() {
        let tricky = fact("Emails\nsource: chat", "2026-12-16");
        let text = tricky.as_file().unwrap();
        let read = Fact::read(Path::new("a.md"), &text).unwrap();
        assert_eq!(read, tricky);
    }

    #[test]
    fn a_file_with_no_or_broken_fields_is_no_fact() {
        for text in [
            "Only text.\n",
            "---\ntype: wish\n---\nText\n",
            "---\na: b\n",
        ] {
            assert!(Fact::read(Path::new("a.md"), text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_small_difference_in_the_description_is_the_same_fact() {
        let emails = fact("Which emails need an answer", "2026-12-16");
        assert!(emails.is_about_the_same_as(" which emails need an answer. "));
        assert!(!emails.is_about_the_same_as("Which emails to delete"));
    }
}
