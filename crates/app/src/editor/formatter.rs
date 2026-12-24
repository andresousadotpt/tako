use std::fs;
use std::path::Path;

use serde_json::Value;

const GIT: &str = ".git";
const PACKAGE: &str = "package.json";
const PRETTIER_KEY: &str = "prettier";
const PRETTIER_FILES: [&str; 2] = [".prettierrc", "prettier.config."];
const BIOME_FILES: [&str; 4] = ["biome.json", "biome.jsonc", ".biome.json", ".biome.jsonc"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formatter {
    Prettier,
    Biome,
}

impl Formatter {
    pub fn this_repo_uses_it(self) -> &'static str {
        match self {
            Formatter::Prettier => "This repo uses Prettier",
            Formatter::Biome => "This repo uses Biome",
        }
    }

    pub fn of_the_repo(file: &Path) -> Option<Formatter> {
        let folders: Vec<&Path> = file.ancestors().skip(1).collect();
        let top = folders
            .iter()
            .position(|folder| folder.join(GIT).exists())?;
        folders[..=top].iter().find_map(|folder| set_up_in(folder))
    }
}

fn set_up_in(folder: &Path) -> Option<Formatter> {
    let names: Vec<String> = fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    let is_of_prettier = |name: &String| PRETTIER_FILES.iter().any(|file| name.starts_with(file));
    let has_prettier = names.iter().any(is_of_prettier) || package_sets_up_prettier(folder);
    let has_biome = || {
        names
            .iter()
            .any(|name| BIOME_FILES.contains(&name.as_str()))
    };
    if has_prettier {
        Some(Formatter::Prettier)
    } else {
        has_biome().then_some(Formatter::Biome)
    }
}

fn package_sets_up_prettier(folder: &Path) -> bool {
    let package = fs::read_to_string(folder.join(PACKAGE)).unwrap_or_default();
    let package: Value = serde_json::from_str(&package).unwrap_or_default();
    package.get(PRETTIER_KEY).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(files: &[(&str, &str)], file: &str) -> Option<Formatter> {
        let home = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = home.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Formatter::of_the_repo(&home.path().join(file))
    }

    #[test]
    fn a_config_of_the_repo_sets_the_formatter() {
        let of = |config, text| found(&[("web/.git", ""), (config, text)], "web/src/net.ts");
        let prettier = Some(Formatter::Prettier);
        assert_eq!(of("web/.prettierrc", "{}"), prettier);
        assert_eq!(of("web/.prettierrc.yaml", ""), prettier);
        assert_eq!(of("web/prettier.config.mjs", ""), prettier);
        assert_eq!(of("web/package.json", r#"{"prettier": {}}"#), prettier);
        assert_eq!(of("web/biome.jsonc", ""), Some(Formatter::Biome));
        for (path, text) in [
            ("web/.prettierignore", ""),
            (
                "web/package.json",
                r#"{"devDependencies": {"prettier": "3"}}"#,
            ),
            ("web/other/biome.json", ""),
            (".prettierrc", ""),
        ] {
            assert_eq!(of(path, text), None, "{path}");
        }
    }

    #[test]
    fn the_nearest_config_wins() {
        let files = [
            ("web/.git", ""),
            ("web/.prettierrc", ""),
            ("web/apps/site/biome.json", ""),
        ];
        let site = found(&files, "web/apps/site/src/net.ts");
        assert_eq!(site, Some(Formatter::Biome));
        let admin = found(&files, "web/apps/admin/net.ts");
        assert_eq!(admin, Some(Formatter::Prettier));
    }

    #[test]
    fn a_file_with_no_repo_has_no_formatter() {
        assert_eq!(found(&[("web/.prettierrc", "")], "web/net.ts"), None);
    }
}
