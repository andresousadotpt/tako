use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tako_protocol::syntax_themes::{self, SyntaxTheme};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Yours {
    files: BTreeMap<PathBuf, Vec<SyntaxTheme>>,
}

impl Yours {
    pub fn themes(&self) -> impl Iterator<Item = &SyntaxTheme> {
        self.files.values().flatten()
    }

    pub fn read_again(&self, home: &Path) -> Yours {
        let files = syntax_themes::files(home).into_iter();
        Yours {
            files: files
                .filter_map(|path| self.read_or_keep(&path).map(|themes| (path, themes)))
                .collect(),
        }
    }

    fn read_or_keep(&self, path: &Path) -> Option<Vec<SyntaxTheme>> {
        match syntax_themes::read(path) {
            Ok(file) => Some(file.themes),
            Err(error) => {
                tracing::warn!(?error, "can't read a syntax theme file");
                self.files.get(path).cloned()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn names(yours: &Yours) -> Vec<&str> {
        yours.themes().map(|theme| theme.name.as_str()).collect()
    }

    fn file(name: &str) -> String {
        format!(r#"{{"themes": [{{"name": "{name}", "appearance": "dark", "style": {{}}}}]}}"#)
    }

    #[test]
    fn a_broken_file_keeps_its_last_good_themes() {
        let home = tempfile::tempdir().unwrap();
        let folder = syntax_themes::folder(home.path());
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.json"), file("First")).unwrap();
        fs::write(folder.join("b.json"), "{").unwrap();
        let yours = Yours::default().read_again(home.path());
        assert_eq!(names(&yours), ["First"]);

        fs::write(folder.join("a.json"), "{").unwrap();
        fs::write(folder.join("b.json"), file("Second")).unwrap();
        let yours = yours.read_again(home.path());
        assert_eq!(names(&yours), ["First", "Second"]);

        fs::remove_file(folder.join("a.json")).unwrap();
        assert_eq!(names(&yours.read_again(home.path())), ["Second"]);
    }
}
