use std::path::Path;

use gpui_component::input::TabSize;
use tako_protocol::language_server::Indent;

pub const PLAIN_TEXT: Language = Language {
    grammar: "text",
    name: "Plain text",
};

const LARGE_FILE: usize = 1024 * 1024;
const LONG_LINE: usize = 10_000;
const SPACES_OF_A_TAB: usize = 4;
const LINES_TO_READ_THE_INDENT_FROM: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    pub grammar: &'static str,
    pub name: &'static str,
}

impl Language {
    pub fn is_rust(self) -> bool {
        self.grammar == "rust"
    }

    pub fn is_markdown(self) -> bool {
        self.grammar == "markdown"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMode {
    pub is_plain: bool,
    pub wraps: bool,
}

pub fn language_of(path: &Path) -> Language {
    let name = lowercase(path.file_name());
    let extension = lowercase(path.extension());
    let (grammar, name) = match (name.as_str(), extension.as_str()) {
        (".bashrc" | ".bash_profile" | ".profile" | ".zshrc" | ".zprofile" | ".zshenv", _)
        | (_, "sh" | "bash" | "zsh") => ("bash", "Bash"),
        ("cargo.lock", _) | (_, "toml") => ("toml", "TOML"),
        (_, "rs") => ("rust", "Rust"),
        (_, "ts" | "mts" | "cts") => ("typescript", "TypeScript"),
        (_, "tsx") => ("tsx", "TypeScript"),
        (_, "js" | "mjs" | "cjs" | "jsx") => ("javascript", "JavaScript"),
        (_, "json" | "jsonc") => ("json", "JSON"),
        (_, "yaml" | "yml") => ("yaml", "YAML"),
        (_, "md" | "markdown") => ("markdown", "Markdown"),
        (_, "py" | "pyi") => ("python", "Python"),
        (_, "go") => ("go", "Go"),
        (_, "html" | "htm") => ("html", "HTML"),
        (_, "css") => ("css", "CSS"),
        _ => return PLAIN_TEXT,
    };
    Language { grammar, name }
}

pub fn mode_of(text: &str, language: Language) -> TextMode {
    let is_plain = text.len() > LARGE_FILE || text.split('\n').any(|line| line.len() > LONG_LINE);
    TextMode {
        is_plain,
        wraps: !is_plain && language.is_markdown(),
    }
}

pub fn indent_of(text: &str, language: Language) -> TabSize {
    let first_indent = text
        .lines()
        .take(LINES_TO_READ_THE_INDENT_FROM)
        .find_map(indent_of_line);
    let usual = match language.grammar {
        "go" => LineIndent::Tab,
        "rust" | "python" => LineIndent::Spaces(4),
        _ => LineIndent::Spaces(2),
    };
    match first_indent.unwrap_or(usual) {
        LineIndent::Tab => TabSize {
            tab_size: SPACES_OF_A_TAB,
            hard_tabs: true,
        },
        LineIndent::Spaces(tab_size) => TabSize {
            tab_size,
            hard_tabs: false,
        },
    }
}

pub fn as_an_indent(tab: TabSize) -> Indent {
    if tab.hard_tabs {
        Indent::Tabs
    } else {
        Indent::Spaces(tab.tab_size as u32)
    }
}

enum LineIndent {
    Tab,
    Spaces(usize),
}

fn indent_of_line(line: &str) -> Option<LineIndent> {
    if line.starts_with('\t') {
        return Some(LineIndent::Tab);
    }
    let spaces = line.len() - line.trim_start_matches(' ').len();
    let has_text = !line.trim().is_empty();
    (has_text && matches!(spaces, 2 | 4 | 8)).then_some(LineIndent::Spaces(spaces))
}

fn lowercase(name: Option<&std::ffi::OsStr>) -> String {
    name.map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use gpui_component::highlighter::LanguageRegistry;

    use super::*;

    const RUST: Language = Language {
        grammar: "rust",
        name: "Rust",
    };
    const MARKDOWN: Language = Language {
        grammar: "markdown",
        name: "Markdown",
    };

    #[test]
    fn each_language_has_a_grammar() {
        let files = [
            ("src/main.rs", "Rust"),
            ("lib/net.ts", "TypeScript"),
            ("src/App.tsx", "TypeScript"),
            ("index.jsx", "JavaScript"),
            ("package.json", "JSON"),
            (".github/workflows/ci.yml", "YAML"),
            ("Cargo.lock", "TOML"),
            ("README.MD", "Markdown"),
            ("tool.py", "Python"),
            ("main.go", "Go"),
            ("scripts/build.sh", "Bash"),
            (".zshrc", "Bash"),
            ("index.html", "HTML"),
            ("site.css", "CSS"),
        ];
        for (path, name) in files {
            let language = language_of(Path::new(path));
            assert_eq!(language.name, name, "{path}");
            let known = LanguageRegistry::singleton().language(language.grammar);
            assert!(known.is_some(), "{path} has no grammar");
        }
    }

    #[test]
    fn other_files_are_plain_text() {
        for path in ["LICENSE", "Main.java", "data.csv", ""] {
            assert_eq!(language_of(Path::new(path)), PLAIN_TEXT, "{path}");
        }
    }

    #[test]
    fn a_large_file_or_a_long_line_opens_in_plain_mode() {
        let short_lines = "let a = 1;\n".repeat(10);
        let large = "let a = 1;\n".repeat(LARGE_FILE / 11 + 1);
        let long_line = "a".repeat(LONG_LINE + 1);
        assert!(!mode_of(&short_lines, RUST).is_plain);
        assert!(!mode_of(&"a".repeat(LONG_LINE), RUST).is_plain);
        assert!(mode_of(&large, RUST).is_plain);
        assert!(mode_of(&long_line, RUST).is_plain);
    }

    #[test]
    fn only_markdown_wraps() {
        assert!(mode_of("# Title\n", MARKDOWN).wraps);
        assert!(!mode_of("fn main() {}\n", RUST).wraps);
    }

    #[test]
    fn the_first_indented_line_sets_the_indent() {
        let indent = |text: &str| {
            let indent = indent_of(text, RUST);
            (indent.tab_size, indent.hard_tabs)
        };
        assert_eq!(indent("a {\n  b\n}\n"), (2, false));
        assert_eq!(indent("a {\n\tb\n}\n"), (4, true));
        assert_eq!(indent("a {\n   \n    b\n}\n"), (4, false));
        assert_eq!(indent(""), (4, false));
    }
}
