use std::path::Path;

use serde_json::Value;

use super::arm::NO_FRONTMATTER;
use crate::settings;
use crate::yaml::{self, split_frontmatter};

pub fn set_field(text: &str, key: &[&str], value: &Value) -> Result<String, String> {
    let split = split_frontmatter(text).map_err(|error| error.to_string())?;
    let fields = split.yaml.ok_or(NO_FRONTMATTER)?;
    let key: Vec<String> = key.iter().map(|part| part.to_string()).collect();
    let changed = settings::set_value(fields, &key, value).map_err(|error| format!("{error:?}"))?;
    let line_end = if changed.ends_with('\n') { "" } else { "\n" };
    Ok(text.replacen(fields, &format!("{changed}{line_end}"), 1))
}

pub fn fields_of(text: &str) -> Result<Value, String> {
    let split = split_frontmatter(text).map_err(|error| error.to_string())?;
    let fields = split.yaml.ok_or(NO_FRONTMATTER)?;
    yaml::parse(Path::new(""), fields).map_err(|error| error.message)
}

pub fn set_body(text: &str, body: &str) -> Result<String, String> {
    let split = split_frontmatter(text).map_err(|error| error.to_string())?;
    split.yaml.ok_or(NO_FRONTMATTER)?;
    let fields = text.strip_suffix(split.body).unwrap_or(text);
    Ok(format!("{fields}\n{body}\n"))
}

pub fn new_file(name: &str, body: &str) -> String {
    format!("---\nname: {name}\n---\n\n{}\n", body.trim())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_the_field_changes() {
        let text = "---\nname: fix-ci # its name\nmode: ask\n---\n\nname: fix-ci\nmode: ask\n";
        assert_eq!(
            set_field(text, &["mode"], &json!("read-only")).unwrap(),
            "---\nname: fix-ci # its name\nmode: read-only\n---\n\nname: fix-ci\nmode: ask\n"
        );
        assert_eq!(
            set_field(text, &["reports"], &json!("tako")).unwrap(),
            "---\nname: fix-ci # its name\nmode: ask\nreports: tako\n---\n\nname: fix-ci\nmode: ask\n"
        );
    }

    #[test]
    fn a_file_with_no_fields_isnt_changed() {
        assert_eq!(
            set_field("Fix it.\n", &["mode"], &json!("ask")).unwrap_err(),
            NO_FRONTMATTER
        );
    }
}
