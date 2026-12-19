use std::path::Path;

pub const FALLBACK: &str = "session";

pub fn from_folder(folder: &Path) -> String {
    let last_part = folder
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let name = dashed(&last_part);
    if name.is_empty() {
        FALLBACK.to_string()
    } else {
        name
    }
}

fn dashed(text: &str) -> String {
    let mut name = String::new();
    let mut in_run = false;
    for character in text.chars() {
        if is_kept(character) {
            name.push(character);
            in_run = false;
        } else if !in_run {
            name.push('-');
            in_run = true;
        }
    }
    name.trim_matches('-').to_string()
}

fn is_kept(character: char) -> bool {
    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
}

pub fn unique(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    if !is_taken(name) {
        return name.to_string();
    }
    (2..)
        .map(|number| format!("{name}-{number}"))
        .find(|candidate| !is_taken(candidate))
        .unwrap_or_else(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_last_part_of_the_folder() {
        assert_eq!(from_folder(Path::new("/Users/example/repos/api")), "api");
    }

    #[test]
    fn lowercases_and_dashes_other_characters() {
        assert_eq!(from_folder(Path::new("/repos/My App!")), "my-app");
        assert_eq!(from_folder(Path::new("/repos/web_v2.old")), "web-v2-old");
        assert_eq!(from_folder(Path::new("/repos/café")), "caf");
    }

    #[test]
    fn an_empty_name_becomes_session() {
        assert_eq!(from_folder(Path::new("/")), FALLBACK);
        assert_eq!(from_folder(Path::new("/repos/!!!")), FALLBACK);
    }

    #[test]
    fn adds_a_number_until_the_name_is_free() {
        let taken = ["api", "api-2"];
        assert_eq!(unique("api", |name| taken.contains(&name)), "api-3");
        assert_eq!(unique("web", |name| taken.contains(&name)), "web");
    }
}
