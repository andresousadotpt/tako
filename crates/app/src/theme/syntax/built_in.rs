use std::sync::LazyLock;

use tako_protocol::syntax_themes::{SyntaxTheme, parse};

const FILES: [&str; 4] = [
    include_str!("tako.json"),
    include_str!("github.json"),
    include_str!("vs-code.json"),
    include_str!("catppuccin-mocha.json"),
];

static THEMES: LazyLock<Vec<SyntaxTheme>> = LazyLock::new(|| {
    FILES
        .iter()
        .filter_map(|file| parse(file).ok())
        .flat_map(|file| file.themes)
        .collect()
});

pub fn themes() -> &'static [SyntaxTheme] {
    &THEMES
}
