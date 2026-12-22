use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::storage::FileError;

pub const SETTING: &str = "syntax_theme";
const FOLDER: &str = "syntax-themes";
const EXTENSION: &str = "json";

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ThemeFile {
    pub themes: Vec<SyntaxTheme>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SyntaxTheme {
    pub name: String,
    pub appearance: Appearance,
    pub style: Style,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Style {
    #[serde(default)]
    pub syntax: BTreeMap<String, Option<NameStyle>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NameStyle {
    pub color: Option<HexColor>,
    pub font_style: Option<FontStyle>,
    pub font_weight: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct HexColor(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontStyle {
    Normal,
    Italic,
    Oblique,
}

impl HexColor {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for HexColor {
    type Error = String;

    fn try_from(text: String) -> Result<HexColor, String> {
        let is_color = text.strip_prefix('#').is_some_and(|digits| {
            matches!(digits.len(), 3 | 4 | 6 | 8)
                && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
        });
        match is_color {
            true => Ok(HexColor(text)),
            false => Err(format!("{text:?} isn't a color. Write it like #1C4D8D.")),
        }
    }
}

pub fn folder(home: &Path) -> PathBuf {
    home.join(FOLDER)
}

pub fn files(home: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder(home)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension() == Some(OsStr::new(EXTENSION)) && path.is_file())
        .collect();
    files.sort();
    files
}

pub fn read(path: &Path) -> Result<ThemeFile, FileError> {
    let text = fs::read_to_string(path).map_err(|error| FileError {
        path: path.to_path_buf(),
        line: None,
        column: None,
        message: format!("Can't read the file: {error}"),
    })?;
    parse(&text).map_err(|error| FileError {
        path: path.to_path_buf(),
        line: Some(error.line() as u64),
        column: Some(error.column() as u64),
        message: without_place(&error),
    })
}

pub fn parse(text: &str) -> serde_json::Result<ThemeFile> {
    serde_json::from_str(text)
}

fn without_place(error: &serde_json::Error) -> String {
    let message = error.to_string();
    let place = format!(" at line {} column {}", error.line(), error.column());
    message.strip_suffix(&place).unwrap_or(&message).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_THEMES: &str = r##"{
    "name": "My colors",
    "author": "You",
    "themes": [
        {
            "name": "My colors light",
            "appearance": "light",
            "style": { "background": "#fff", "syntax": { "keyword": { "color": "#7E22CE" } } }
        },
        {
            "name": "My colors dark",
            "appearance": "dark",
            "style": {
                "syntax": {
                    "comment": { "color": "#8A8A8Aff", "font_style": "italic", "font_weight": null },
                    "keyword": null,
                    "made.up": { "color": "#abc" }
                }
            }
        }
    ]
}"##;

    #[test]
    fn a_zed_file_holds_several_themes() {
        let themes = parse(TWO_THEMES).unwrap().themes;
        assert_eq!(themes.len(), 2);
        assert_eq!(themes[0].appearance, Appearance::Light);
        assert_eq!(themes[1].name, "My colors dark");
        let comment = themes[1].style.syntax["comment"].as_ref().unwrap();
        assert_eq!(comment.color.as_ref().unwrap().as_str(), "#8A8A8Aff");
        assert_eq!(comment.font_style, Some(FontStyle::Italic));
        assert_eq!(themes[1].style.syntax["keyword"], None);
    }

    #[test]
    fn a_broken_file_has_the_place_of_the_error() {
        let home = tempfile::tempdir().unwrap();
        let folder = folder(home.path());
        fs::create_dir(&folder).unwrap();
        let file = folder.join("mine.json");
        fs::write(&file, TWO_THEMES.replace("#7E22CE", "purple")).unwrap();
        let error = read(&file).unwrap_err();
        assert_eq!((error.path, error.line), (file.clone(), Some(8)));
        assert_eq!(
            error.message,
            "\"purple\" isn't a color. Write it like #1C4D8D."
        );
        fs::write(&file, "{").unwrap();
        assert_eq!(read(&file).unwrap_err().line, Some(1));
    }

    #[test]
    fn only_json_files_in_the_folder_count() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(files(home.path()), Vec::<PathBuf>::new());
        let folder = folder(home.path());
        fs::create_dir_all(folder.join("folder.json")).unwrap();
        for name in ["b.json", "a.json", "notes.txt"] {
            fs::write(folder.join(name), "").unwrap();
        }
        let expected = [folder.join("a.json"), folder.join("b.json")];
        assert_eq!(files(home.path()), expected);
    }

    #[test]
    fn a_color_is_a_hash_with_hex_digits() {
        for text in ["#abc", "#ABCD", "#1C4D8D", "#1C4D8D80"] {
            assert!(HexColor::try_from(text.to_string()).is_ok(), "{text}");
        }
        for text in ["", "#", "1C4D8D", "#12345", "#GGGGGG", "red"] {
            assert!(HexColor::try_from(text.to_string()).is_err(), "{text}");
        }
    }
}
