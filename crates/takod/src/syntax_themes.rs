use std::path::Path;

use tako_protocol::storage::FileCheckResult;
use tako_protocol::syntax_themes;

pub fn check(home: &Path, found: &mut FileCheckResult) {
    for file in syntax_themes::files(home) {
        found.errors.extend(syntax_themes::read(&file).err());
        found.checked.push(file);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_broken_theme_file_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        let folder = syntax_themes::folder(home.path());
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("good.json"), r#"{"themes": []}"#).unwrap();
        fs::write(folder.join("broken.json"), "{\n  \"themes\": [}\n").unwrap();
        let mut found = FileCheckResult::default();
        check(home.path(), &mut found);
        assert_eq!(found.checked.len(), 2);
        assert_eq!(found.errors.len(), 1);
        assert_eq!(found.errors[0].path, folder.join("broken.json"));
        assert_eq!(found.errors[0].line, Some(2));
    }
}
