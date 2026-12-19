use std::collections::BTreeMap;

use super::files::{ConfigFile, Content, Ignored};

pub type Hashes = BTreeMap<String, String>;

pub fn hashes(files: &[ConfigFile]) -> Hashes {
    files
        .iter()
        .map(|file| (file.path.clone(), content_hash(&file.content)))
        .collect()
}

pub fn content_hash(content: &Content) -> String {
    match content {
        Content::Text(bytes) => bytes_hash(bytes),
        Content::Ignored(ignored) => bytes_hash(ignored_marker(*ignored).as_bytes()),
        Content::Unreadable(_) => bytes_hash(b"unreadable"),
    }
}

pub fn bytes_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn digest(hashes: &Hashes) -> String {
    let mut hasher = blake3::Hasher::new();
    for (path, hash) in hashes {
        hasher.update(path.as_bytes());
        hasher.update(b"\0");
        hasher.update(hash.as_bytes());
        hasher.update(b"\n");
    }
    hasher.finalize().to_hex().to_string()
}

fn ignored_marker(ignored: Ignored) -> &'static str {
    match ignored {
        Ignored::LinkOutside => "ignored: link outside",
        Ignored::LinkLoop => "ignored: link loop",
        Ignored::NotAFile => "ignored: not a file",
        Ignored::TooBig => "ignored: too big",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_file(path: &str, text: &str) -> ConfigFile {
        ConfigFile {
            path: path.to_string(),
            content: Content::Text(text.as_bytes().to_vec()),
            agents: Vec::new(),
        }
    }

    #[test]
    fn a_file_hash_is_the_blake3_of_its_bytes() {
        let found = hashes(&[text_file(".agents/mcp.json", "{}")]);
        assert_eq!(
            found[".agents/mcp.json"],
            blake3::hash(b"{}").to_hex().to_string()
        );
    }

    #[test]
    fn any_change_even_a_space_changes_the_digest() {
        let before = digest(&hashes(&[text_file(".tako/a.yaml", "run: x")]));
        let after = digest(&hashes(&[text_file(".tako/a.yaml", "run: x ")]));
        assert_ne!(before, after);
    }

    #[test]
    fn a_renamed_file_changes_the_digest() {
        let before = digest(&hashes(&[text_file(".tako/a.yaml", "run: x")]));
        let after = digest(&hashes(&[text_file(".tako/b.yaml", "run: x")]));
        assert_ne!(before, after);
    }

    #[test]
    fn the_digest_doesnt_depend_on_the_order_files_come_in() {
        let one = text_file(".tako/a.yaml", "a");
        let two = text_file(".tako/b.yaml", "b");
        assert_eq!(
            digest(&hashes(&[one.clone(), two.clone()])),
            digest(&hashes(&[two, one]))
        );
    }
}
