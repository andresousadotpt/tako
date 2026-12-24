use std::path::Path;

use serde::{Deserialize, Serialize};
use tako_protocol::storage::FileError;

use super::Group;
use super::why::plain_text;
use crate::yaml;

pub const MAX_BYTES: usize = 64 * 1024;

const MAX_WHY: usize = 1_000;
const MAX_WHAT: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryFile {
    pub(super) why: Option<String>,
    pub(super) main: Vec<String>,
    pub(super) side_effects: Vec<Group>,
}

#[derive(Deserialize)]
struct Written {
    why: Option<String>,
    #[serde(default)]
    main: Vec<String>,
    #[serde(default)]
    side_effects: Vec<SideEffect>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SideEffect {
    Path(String),
    WithText {
        what: Option<String>,
        paths: Vec<String>,
    },
}

impl StoryFile {
    pub fn parse(
        path: &Path,
        bytes: &[u8],
        known_values: &[impl AsRef<str>],
    ) -> Result<StoryFile, FileError> {
        if bytes.len() > MAX_BYTES {
            let message = format!("The story file is over {MAX_BYTES} bytes.");
            return Err(yaml::file_error(path, message));
        }
        let text = str::from_utf8(bytes)
            .map_err(|_| yaml::file_error(path, "The story file isn't UTF-8."))?;
        let written: Written = yaml::parse(path, text)?;
        let shown = |text: Option<String>, limit| plain_text(&text?, limit, known_values);
        Ok(StoryFile {
            why: shown(written.why, MAX_WHY),
            main: written.main,
            side_effects: written
                .side_effects
                .into_iter()
                .map(|side_effect| match side_effect {
                    SideEffect::Path(path) => Group::of_one(&path),
                    SideEffect::WithText { what, paths } => Group {
                        what: shown(what, MAX_WHAT),
                        paths,
                    },
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use tako_redact::REDACTED;

    use super::*;

    const TOKEN: &str = "sample-token-value";

    fn parse(text: &str) -> Result<StoryFile, FileError> {
        StoryFile::parse(Path::new("story.yaml"), text.as_bytes(), &[TOKEN])
    }

    #[test]
    fn a_side_effect_is_a_path_or_a_line_with_paths() {
        let text = "why: Writes failed on Wi-Fi.\nmain: [src/client.ts]\nside_effects:\n    - what: 2 new tests\n      paths: [a.test.ts, b.test.ts]\n    - src/index.ts\n";
        let file = parse(text).unwrap();
        assert_eq!(file.why.as_deref(), Some("Writes failed on Wi-Fi."));
        assert_eq!(file.main, ["src/client.ts"]);
        let tests = Group {
            what: Some("2 new tests".to_string()),
            paths: vec!["a.test.ts".to_string(), "b.test.ts".to_string()],
        };
        assert_eq!(file.side_effects, [tests, Group::of_one("src/index.ts")]);
    }

    #[test]
    fn every_field_can_be_left_out() {
        assert_eq!(parse("{}").unwrap(), StoryFile::default());
        let file = parse("side_effects: [{paths: [a.rs]}]").unwrap();
        assert_eq!(file.side_effects, [Group::of_one("a.rs")]);
    }

    #[test]
    fn yaml_that_doesnt_parse_is_an_error() {
        for text in ["main: [", "main: {a: b}", "- a.rs", "side_effects: [{}]"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_file_over_the_limit_is_an_error() {
        let start = "main: [a.rs]\n";
        let fits = format!("{start}#{}", "a".repeat(MAX_BYTES - start.len() - 1));
        assert!(parse(&fits).is_ok());
        assert!(parse(&format!("{fits}a")).is_err());
    }

    #[test]
    fn a_file_that_isnt_utf_8_is_an_error() {
        let bytes = b"main: [\xff]";
        assert!(StoryFile::parse(Path::new("story.yaml"), bytes, &[TOKEN]).is_err());
    }

    #[test]
    fn long_texts_are_cut() {
        let long = "é".repeat(2_000);
        let text = format!("why: {long}\nside_effects: [{{what: {long}, paths: [a.rs]}}]");
        let file = parse(&text).unwrap();
        assert_eq!(file.why.unwrap().chars().count(), MAX_WHY);
        let what = file.side_effects[0].what.as_ref().unwrap();
        assert_eq!(what.chars().count(), MAX_WHAT);
    }

    #[test]
    fn secrets_are_redacted_before_the_cut() {
        let before = "a".repeat(MAX_WHAT - 5);
        let text = format!(
            "why: Uses {TOKEN}\nside_effects: [{{what: '{before} {TOKEN}', paths: [a.rs]}}]"
        );
        let file = parse(&text).unwrap();
        assert_eq!(file.why.unwrap(), format!("Uses {REDACTED}"));
        let what = file.side_effects[0].what.as_ref().unwrap();
        assert!(!what.contains(&TOKEN[..4]), "{what}");
    }
}
