use std::path::Path;

const MOST_SHOWN_CHARS: usize = 40;
const NAMES_TAKO_USES: [&str; 2] = ["local", "folder"];

pub fn check(name: &str) -> Result<(), String> {
    if is_kebab_case(name) {
        return Ok(());
    }
    Err(format!(
        "{name:?} isn't a name. Use small letters, digits, and single hyphens, like rust-reviewer."
    ))
}

pub fn check_matches_file(name: &str, path: &Path) -> Result<(), String> {
    check(name)?;
    let stem = of_file(path);
    if stem == name {
        return Ok(());
    }
    Err(format!(
        "The name is {name}, but the file is named {stem}. They must match."
    ))
}

pub fn check_is_free(name: &str, what: &str) -> Result<(), String> {
    if NAMES_TAKO_USES.contains(&name) {
        return Err(format!(
            "A {what} can't be named {name}. tako uses that name for its own folders."
        ));
    }
    Ok(())
}

pub fn check_shown(shown_name: &str) -> Result<(), String> {
    check_line(shown_name, "shown_name", MOST_SHOWN_CHARS)
}

pub fn check_line(text: &str, field: &str, most_chars: usize) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{field} is empty. Write it, or remove the field."));
    }
    if text.chars().count() > most_chars {
        return Err(format!(
            "{field} is over {most_chars} characters. Make it shorter."
        ));
    }
    if tako_terminal::visible(text) != text || text.contains('\n') {
        return Err(format!(
            "{field} has a character that you can't see. Remove it."
        ));
    }
    Ok(())
}

pub fn of_file(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_kebab_case(name: &str) -> bool {
    name.split('-').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|char| char.is_ascii_lowercase() || char.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_small_letters_digits_and_single_hyphens() {
        for good in ["reviewer", "rust-reviewer", "sql2"] {
            assert_eq!(check(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            "Reviewer",
            "rust reviewer",
            "-a",
            "a-",
            "a--b",
            "../a",
            "é",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_name_matches_its_file() {
        let file = Path::new("/repo/.tako/arms/reviewer.md");
        assert_eq!(check_matches_file("reviewer", file), Ok(()));
        assert_eq!(
            check_matches_file("rust-reviewer", file),
            Err(
                "The name is rust-reviewer, but the file is named reviewer. They must match."
                    .to_string()
            )
        );
    }
}
