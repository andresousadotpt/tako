use std::path::Path;

pub const WINDOW_LINES: usize = 60;
pub const MAX_CODE_FILE_BYTES: u64 = 1024 * 1024;
const BINARY_CHECK_BYTES: usize = 8 * 1024;

pub type ChunkId = [u8; 32];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub id: ChunkId,
    pub start_line: u32,
    pub end_line: u32,
    pub text: String,
}

pub fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(BINARY_CHECK_BYTES).any(|byte| *byte == 0)
}

pub fn cut(repo_key: &str, path: &str, text: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines
        .chunks(WINDOW_LINES)
        .enumerate()
        .map(|(window, window_lines)| {
            let text = window_lines.concat();
            let start_line = window * WINDOW_LINES + 1;
            Chunk {
                id: chunk_id(repo_key, path, &text),
                start_line: line_number(start_line),
                end_line: line_number(start_line + window_lines.len() - 1),
                text,
            }
        })
        .collect()
}

fn line_number(line: usize) -> u32 {
    u32::try_from(line).unwrap_or(u32::MAX)
}

pub fn chunk_id(repo_key: &str, path: &str, text: &str) -> ChunkId {
    let mut hasher = blake3::Hasher::new();
    for part in [repo_key, path, text] {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    *hasher.finalize().as_bytes()
}

pub fn chunk_id_text(id: &ChunkId) -> String {
    blake3::Hash::from_bytes(*id).to_hex().to_string()
}

pub const MARKDOWN: &str = "markdown";

pub fn language(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let language = match extension.as_str() {
        "rs" => "rust",
        "ts" | "tsx" | "mts" | "cts" => "typescript",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "py" => "python",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "rb" => "ruby",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        "cs" => "csharp",
        "php" => "php",
        "sh" | "bash" | "zsh" => "shell",
        "sql" => "sql",
        "md" | "markdown" => MARKDOWN,
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "json" => "json",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        _ => return None,
    };
    Some(language)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered_lines(count: usize) -> String {
        (1..=count).map(|line| format!("line {line}\n")).collect()
    }

    #[test]
    fn cuts_sixty_line_windows() {
        let chunks = cut("github.com/acme/api", "src/lib.rs", &numbered_lines(130));
        let lines: Vec<(u32, u32)> = chunks
            .iter()
            .map(|chunk| (chunk.start_line, chunk.end_line))
            .collect();
        assert_eq!(lines, [(1, 60), (61, 120), (121, 130)]);
    }

    #[test]
    fn the_same_text_in_another_file_is_another_chunk() {
        let first = chunk_id("github.com/acme/api", "a.rs", "fn main() {}\n");
        let second = chunk_id("github.com/acme/api", "b.rs", "fn main() {}\n");
        assert_ne!(first, second);
    }

    #[test]
    fn the_parts_of_an_id_cannot_run_into_each_other() {
        assert_ne!(chunk_id("ab", "c", "d"), chunk_id("a", "bc", "d"));
    }

    #[test]
    fn a_nul_byte_means_binary() {
        assert!(is_binary(b"PNG\0data"));
        assert!(!is_binary(b"fn main() {}\n"));
    }

    #[test]
    fn knows_common_languages() {
        assert_eq!(language(Path::new("src/net/retry.rs")), Some("rust"));
        assert_eq!(language(Path::new("App.TSX")), Some("typescript"));
        assert_eq!(language(Path::new("LICENSE")), None);
    }
}
