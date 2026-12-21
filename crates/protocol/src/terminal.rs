use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppCheckCode {
    pub code: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridSize {
    pub columns: u16,
    pub rows: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalColors {
    pub text: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub colors: [Rgb; 16],
    pub dark: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAColor;

impl fmt::Display for NotAColor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a color looks like #1e90ff")
    }
}

impl std::error::Error for NotAColor {}

impl From<Rgb> for String {
    fn from(color: Rgb) -> String {
        format!("#{:02x}{:02x}{:02x}", color.red, color.green, color.blue)
    }
}

impl TryFrom<String> for Rgb {
    type Error = NotAColor;

    fn try_from(text: String) -> Result<Rgb, NotAColor> {
        let digits = text.strip_prefix('#').ok_or(NotAColor)?;
        let is_hex = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !is_hex {
            return Err(NotAColor);
        }
        let value = u32::from_str_radix(digits, 16).map_err(|_| NotAColor)?;
        let [_, red, green, blue] = value.to_be_bytes();
        Ok(Rgb { red, green, blue })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_a_hex_string() {
        let blue = Rgb {
            red: 0x1e,
            green: 0x90,
            blue: 0xff,
        };
        assert_eq!(serde_json::to_string(&blue).unwrap(), "\"#1e90ff\"");
        assert_eq!(serde_json::from_str::<Rgb>("\"#1E90FF\"").unwrap(), blue);
    }

    #[test]
    fn anything_else_is_not_a_color() {
        for text in ["", "1e90ff", "#1e90f", "#1e90fff", "#+e90ff", "#ééé"] {
            assert_eq!(Rgb::try_from(text.to_string()), Err(NotAColor), "{text}");
        }
    }
}
