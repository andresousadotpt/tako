use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::{CARGO_FOLDER, Content, Found};

const CONFIG_NAMES: [&str; 2] = ["config.toml", "config"];
const REGISTRIES: &str = "registries";
const REGISTRY_SETTINGS: [&str; 1] = ["index"];
const SOURCES: &str = "source";
const SOURCE_SETTINGS: [&str; 6] = ["replace-with", "registry", "git", "branch", "tag", "rev"];
const SOURCES_ON_DISK: [&str; 2] = ["directory", "local-registry"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibrarySource {
    Fetched { settings: Vec<String> },
    OnDisk,
}

impl Default for LibrarySource {
    fn default() -> LibrarySource {
        LibrarySource::Fetched {
            settings: Vec::new(),
        }
    }
}

impl Found {
    pub fn library_source(&self, folder: &Path) -> LibrarySource {
        let configs = self.files.iter().filter_map(|(path, content)| {
            let path = self.root.join(path);
            let cargo = path.parent()?;
            let is_config = CONFIG_NAMES.iter().any(|name| path.ends_with(name))
                && cargo.ends_with(CARGO_FOLDER)
                && folder.starts_with(cargo.parent()?);
            match content {
                Content::Text(text) if is_config => Some((path, text.parse::<Table>().ok()?)),
                _ => None,
            }
        });
        let nearest_last: BTreeMap<(usize, PathBuf), Table> = configs
            .map(|(path, config)| ((path.components().count(), path), config))
            .collect();
        let mut settings = Vec::new();
        for config in nearest_last.into_values() {
            if tables(&config, SOURCES).any(|(_, source)| is_on_disk(source)) {
                return LibrarySource::OnDisk;
            }
            settings.extend(settings_of(&config, REGISTRIES, &REGISTRY_SETTINGS));
            settings.extend(settings_of(&config, SOURCES, &SOURCE_SETTINGS));
        }
        LibrarySource::Fetched { settings }
    }
}

fn tables<'a>(config: &'a Table, group: &str) -> impl Iterator<Item = (&'a String, &'a Table)> {
    let group = config.get(group).and_then(Value::as_table);
    group
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name, value.as_table()?)))
}

fn is_on_disk(source: &Table) -> bool {
    SOURCES_ON_DISK
        .iter()
        .any(|name| source.contains_key(*name))
}

fn settings_of(config: &Table, group: &str, names: &[&str]) -> Vec<String> {
    tables(config, group)
        .flat_map(|(entry, table)| {
            names.iter().filter_map(move |name| {
                let value = table.get(*name)?.as_str()?;
                Some(format!(
                    "{group}.{}.{name}={}",
                    quoted(entry),
                    quoted(value)
                ))
            })
        })
        .collect()
}

fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::scan;
    use super::*;

    fn source_of(configs: &[(&str, &str)], folder: &str) -> LibrarySource {
        let repo = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(repo.path()).unwrap();
        fs::create_dir_all(root.join(folder)).unwrap();
        for (place, text) in configs {
            fs::create_dir_all(root.join(place).join(CARGO_FOLDER)).unwrap();
            fs::write(root.join(place).join(".cargo/config.toml"), text).unwrap();
        }
        let folder = root.join(folder);
        scan(&root, &folder, &[]).unwrap().library_source(&folder)
    }

    fn fetched(settings: &[&str]) -> LibrarySource {
        LibrarySource::Fetched {
            settings: settings.iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn only_registries_and_mirrors_reach_the_fetch() {
        let config = r#"
[build]
rustc = "tools/rustc"
[registry]
credential-provider = "tools/login"
[registries.acme]
index = "sparse+https://example.com/index/"
credential-provider = "tools/login"
[source.crates-io]
replace-with = "mirror"
[source.mirror]
registry = "https://example.com/mirror"
"#;
        let expected = fetched(&[
            r#"registries."acme".index="sparse+https://example.com/index/""#,
            r#"source."crates-io".replace-with="mirror""#,
            r#"source."mirror".registry="https://example.com/mirror""#,
        ]);
        assert_eq!(source_of(&[("", config)], ""), expected);
    }

    #[test]
    fn a_name_cant_bring_another_setting() {
        let config = "[registries.'a\".index=\"x\"\nbuild.rustc=\"y']\nindex = 'z'\n";
        assert_eq!(source_of(&[("", config)], ""), fetched(&[]));
        let config = "[registries.'a\".x']\nindex = 'z'\n";
        let expected = fetched(&[r#"registries."a\".x".index="z""#]);
        assert_eq!(source_of(&[("", config)], ""), expected);
    }

    #[test]
    fn libraries_in_the_repo_need_no_fetch() {
        let config = "[source.vendored]\ndirectory = 'vendor'\n";
        assert_eq!(source_of(&[("", config)], ""), LibrarySource::OnDisk);
    }

    #[test]
    fn a_config_counts_only_at_or_above_the_folder() {
        let registry = |name: &str| format!("[registries.{name}]\nindex = '{name}'\n");
        let configs = [
            ("", registry("top")),
            ("app", registry("app")),
            ("app/example", registry("example")),
        ];
        let configs = configs
            .each_ref()
            .map(|(place, text)| (*place, text.as_str()));
        let expected = fetched(&[
            r#"registries."top".index="top""#,
            r#"registries."app".index="app""#,
        ]);
        assert_eq!(source_of(&configs, "app"), expected);
    }
}
