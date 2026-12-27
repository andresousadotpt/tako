use std::path::{Path, PathBuf};

use super::arm::MARKDOWN;
use super::folder::Kind;
use crate::yaml::split_frontmatter;

const FIELDS_A_NEW_NAME_DROPS: [&str; 3] = ["shown_name:", "intent:", "replaces:"];
const NAME: &str = "name:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileText {
    pub text: String,
    pub extension: String,
}

pub fn example_arm(name: &str) -> FileText {
    FileText {
        text: format!(
            "---\nname: {name}\ntools: [read]\n---\n\nSay what this arm checks, and what it must tell you.\n"
        ),
        extension: MARKDOWN.to_string(),
    }
}

pub fn with_a_new_name(original: FileText, name: &str) -> FileText {
    let frontmatter = (original.extension == MARKDOWN)
        .then(|| split_frontmatter(&original.text).ok()?.yaml)
        .flatten();
    let text = match frontmatter.and_then(|yaml| Some((yaml, original.text.split_once(yaml)?))) {
        Some((yaml, (before, after))) => format!("{before}{}{after}", renamed(yaml, name)),
        None => renamed(&original.text, name),
    };
    FileText { text, ..original }
}

fn renamed(yaml: &str, name: &str) -> String {
    let mut is_dropping = false;
    let mut kept = String::new();
    for line in yaml.split_inclusive('\n') {
        if !line.starts_with([' ', '\t']) {
            is_dropping = FIELDS_A_NEW_NAME_DROPS
                .iter()
                .any(|field| line.starts_with(field));
        }
        if is_dropping {
            continue;
        }
        if line.starts_with(NAME) {
            kept.push_str(&format!("{NAME} {name}\n"));
        } else {
            kept.push_str(line);
        }
    }
    kept
}

pub fn file_with_this_name<T>(folder: &Path, kind: &Kind<T>, name: &str) -> Option<PathBuf> {
    kind.extensions
        .iter()
        .map(|extension| folder.join(format!("{name}.{extension}")))
        .find(|path| path.symlink_metadata().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::arm::{self, ARMS};
    use crate::definitions::loop_file;
    use crate::definitions::shipped::{ARM_FILES, LOOP_FILES};

    fn file(text: &str, extension: &str) -> FileText {
        FileText {
            text: text.to_string(),
            extension: extension.to_string(),
        }
    }

    #[test]
    fn the_example_is_an_arm_that_only_reads() {
        let example = example_arm("rollback-check");
        let read = arm::parse(Path::new("rollback-check.md"), &example.text).unwrap();
        assert_eq!(
            read.fields().tools,
            [tako_protocol::arm_file::ArmTool::Read]
        );
    }

    #[test]
    fn every_shipped_file_can_be_copied() {
        for (_, text) in ARM_FILES {
            let copy = with_a_new_name(file(text, "yaml"), "my-copy");
            let read = arm::parse(Path::new("my-copy.yaml"), &copy.text).unwrap();
            assert_eq!((read.shown_name, read.replaces), (None, None));
        }
        for (_, text) in LOOP_FILES {
            let copy = with_a_new_name(file(text, "yaml"), "my-copy");
            let read = loop_file::parse(Path::new("my-copy.yaml"), &copy.text).unwrap();
            assert_eq!((read.fields.shown_name, read.fields.intent), (None, None));
        }
    }

    #[test]
    fn a_copy_keeps_the_rest_of_the_file() {
        let original = "# Ours\nname: a\nshown_name: >\n    Long\n    name\nmodel:\n    name: opus\nprompt: |\n    replaces: nothing\n";
        assert_eq!(
            with_a_new_name(file(original, "yaml"), "b").text,
            "# Ours\nname: b\nmodel:\n    name: opus\nprompt: |\n    replaces: nothing\n"
        );
    }

    #[test]
    fn a_copy_changes_nothing_in_a_markdown_prompt() {
        let original = "---\nname: a\nreplaces: reviewer\n---\nname: the file.\nintent: say it.\n";
        assert_eq!(
            with_a_new_name(file(original, "md"), "b").text,
            "---\nname: b\n---\nname: the file.\nintent: say it.\n"
        );
    }

    #[test]
    fn a_name_is_taken_with_any_extension() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(file_with_this_name(folder.path(), &ARMS, "a"), None);
        let taken = folder.path().join("a.md");
        std::fs::write(&taken, "").unwrap();
        assert_eq!(file_with_this_name(folder.path(), &ARMS, "a"), Some(taken));
    }
}
