use toml::{Table, Value};

use super::{Named, Unreadable, absolute, relative_to_an_unknown_folder};

const TOOLCHAIN: &str = "toolchain";
const CHANNEL: &str = "channel";
const PATH: &str = "path";

pub fn read(text: &str) -> Result<Vec<Named>, Unreadable> {
    let is_a_plain_name = text.lines().count() <= 1 && !text.contains('=');
    if is_a_plain_name {
        let name = relative_to_an_unknown_folder(text.trim());
        return Ok(name.into_iter().collect());
    }
    let file: Table = text.parse().map_err(|_| Unreadable)?;
    let setting = |name: &str| {
        file.get(TOOLCHAIN)
            .and_then(|toolchain| toolchain.get(name))
    };
    let path = setting(PATH).map(|path| match path.as_str() {
        Some(path) => absolute(path),
        None => Named::Unclear(PATH.to_string()),
    });
    let channel = setting(CHANNEL)
        .and_then(Value::as_str)
        .and_then(relative_to_an_unknown_folder);
    Ok(path.into_iter().chain(channel).collect())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_channel_names_no_program() {
        for text in [
            "",
            "stable\n",
            "[toolchain]\nchannel = \"1.92.0\"\ncomponents = [\"clippy\"]\n",
            "toolchain.channel = \"my-toolchain\"",
        ] {
            assert_eq!(read(text), Ok(Vec::new()), "{text}");
        }
    }

    #[test]
    fn a_folder_with_a_toolchain_is_named() {
        for text in ["/opt/rust\n", "[toolchain]\npath = \"/opt/rust\"\n"] {
            let expected = vec![Named::Program(PathBuf::from("/opt/rust"))];
            assert_eq!(read(text), Ok(expected), "{text}");
        }
    }

    #[test]
    fn a_toolchain_file_tako_cant_follow_is_unclear() {
        for (text, value) in [
            ("tools/rust", "tools/rust"),
            ("[toolchain]\npath = \"rust\"\n", "rust"),
            ("[toolchain]\npath = 1\n", "path"),
        ] {
            let expected = vec![Named::Unclear(value.to_string())];
            assert_eq!(read(text), Ok(expected), "{text}");
        }
        assert_eq!(read("[toolchain\nchannel = 1\n"), Err(Unreadable));
    }
}
