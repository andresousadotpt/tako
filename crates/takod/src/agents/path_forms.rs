use std::path::Path;

const ANY_FOLDER: &str = "**";
const GLOB_CHARACTERS: [char; 4] = ['*', '?', '[', '{'];

pub fn forms_of(pattern: &str, folder: &Path) -> Vec<String> {
    let parts: Vec<&str> = pattern.trim_start_matches('/').split('/').collect();
    let folder = folder.to_string_lossy();
    let folder_parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let mut forms: Vec<String> = with_and_without_any_folder(&parts)
        .into_iter()
        .map(|form| format!("/{form}"))
        .collect();
    forms.extend(inside(&parts, &folder_parts));
    let mut seen = Vec::new();
    forms.retain(|form| {
        let is_new = !seen.contains(form);
        seen.push(form.clone());
        is_new
    });
    forms
}

pub fn without_globs(pattern: &str) -> Option<String> {
    let folder = pattern.strip_suffix("/**").unwrap_or(pattern);
    let direct = folder.replace("/**/", "/");
    (!direct.is_empty() && !direct.contains(GLOB_CHARACTERS)).then_some(direct)
}

pub fn regex_of(pattern: &str) -> String {
    let parts: Vec<&str> = pattern.split('/').collect();
    let last = parts.len().saturating_sub(1);
    let parts = parts.iter().enumerate().map(|(index, part)| {
        let slash = if index == last { "" } else { "/" };
        match *part {
            ANY_FOLDER if index == last => ".*".to_string(),
            ANY_FOLDER => "(?:.*/)?".to_string(),
            part => format!("{}{slash}", regex_of_name(part)),
        }
    });
    parts.collect()
}

fn regex_of_name(name: &str) -> String {
    let characters = name.chars().map(|character| match character {
        '*' => "[^/]*".to_string(),
        '?' => "[^/]".to_string(),
        other => regex::escape(&other.to_string()),
    });
    characters.collect()
}

fn inside(parts: &[&str], folder: &[&str]) -> Vec<String> {
    let (Some((part, more_parts)), Some((name, rest))) =
        (parts.split_first(), folder.split_first())
    else {
        return with_and_without_any_folder(parts);
    };
    if *part == ANY_FOLDER {
        let mut found = inside(parts, rest);
        found.extend(inside(more_parts, folder));
        return found;
    }
    if part == name || matches_name(part, name) {
        inside(more_parts, rest)
    } else {
        Vec::new()
    }
}

fn matches_name(part: &str, name: &str) -> bool {
    globset::Glob::new(part).is_ok_and(|glob| glob.compile_matcher().is_match(name))
}

fn with_and_without_any_folder(parts: &[&str]) -> Vec<String> {
    match parts.split_first() {
        None => Vec::new(),
        Some((last, [])) => vec![last.to_string()],
        Some((part, rest)) => {
            let after = with_and_without_any_folder(rest);
            let mut forms: Vec<String> =
                after.iter().map(|form| format!("{part}/{form}")).collect();
            if *part == ANY_FOLDER {
                forms.extend(after);
            }
            forms
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms(pattern: &str) -> Vec<String> {
        forms_of(pattern, Path::new("/work/tree"))
    }

    #[test]
    fn a_file_in_the_folder_also_goes_by_its_path_from_there() {
        assert_eq!(
            forms("/work/tree/src/a.rs"),
            ["/work/tree/src/a.rs", "src/a.rs"]
        );
    }

    #[test]
    fn a_file_elsewhere_has_only_its_full_path() {
        assert_eq!(forms("/etc/**"), ["/etc/**"]);
        assert_eq!(forms("/work/other/a.rs"), ["/work/other/a.rs"]);
    }

    #[test]
    fn any_folder_also_means_no_folder() {
        assert_eq!(
            forms("/work/tree/**/.env"),
            ["/work/tree/**/.env", "/work/tree/.env", "**/.env", ".env"]
        );
    }

    #[test]
    fn an_agent_with_no_globs_gets_the_folder_or_the_plain_file() {
        assert_eq!(without_globs("/home/.ssh/**").unwrap(), "/home/.ssh");
        assert_eq!(without_globs("/work/**/.env").unwrap(), "/work/.env");
        assert_eq!(without_globs("/work/a.rs").unwrap(), "/work/a.rs");
        assert_eq!(without_globs("/work/**/*.rs"), None);
        assert_eq!(without_globs("/**"), None);
    }

    #[test]
    fn a_pattern_as_a_regex_matches_the_same_paths() {
        let matches = |pattern: &str, path: &str| {
            let whole = format!("^{}$", regex_of(pattern));
            regex::Regex::new(&whole).unwrap().is_match(path)
        };
        assert!(matches("/work/**/.env", "/work/.env"));
        assert!(matches("/work/**/.env", "/work/a/b/.env"));
        assert!(!matches("/work/**/.env", "/work/a.env"));
        assert!(!matches("/work/**/.env", "/work/a/xenv"));
        assert!(matches("src/*.rs", "src/a.rs"));
        assert!(!matches("src/*.rs", "src/a/b.rs"));
        assert!(matches("/home/.ssh/**", "/home/.ssh/a/b"));
        assert!(matches("a?.(c)", "ab.(c)"));
    }

    #[test]
    fn a_rule_from_above_the_folder_reaches_into_it() {
        assert!(forms("/work/**").contains(&"**".to_string()));
        assert!(forms("/**/.env").contains(&".env".to_string()));
        assert!(forms("/*/tree/secrets/**").contains(&"secrets/**".to_string()));
    }

    #[test]
    fn a_folder_with_glob_characters_matches_itself() {
        let forms = forms_of("/work/a[1]/b.rs", Path::new("/work/a[1]"));
        assert_eq!(forms, ["/work/a[1]/b.rs", "b.rs"]);
    }
}
