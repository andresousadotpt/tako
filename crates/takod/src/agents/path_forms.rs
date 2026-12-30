use std::path::Path;

const ANY_FOLDER: &str = "**";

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
