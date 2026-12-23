use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::paths::{self, HOME_PREFIX, Slots};
use crate::agents::profile::Protect;

pub const ANY: &str = "*";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scripts {
    pub paths: Vec<PathBuf>,
    pub skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub file: PathBuf,
    pub pointer: String,
    pub reason: String,
}

pub fn read(protect: &Protect, slots: &Slots) -> Result<Scripts, String> {
    let mut found = BTreeSet::new();
    let mut skipped = Vec::new();
    for (file, pointers) in &protect.scripts {
        let file = paths::expand(file, slots)?;
        match parse(&file) {
            Ok(Some(config)) => {
                for (at, value) in pointers
                    .iter()
                    .flat_map(|pointer| matches(&config, pointer))
                {
                    match script_path(value, slots.home) {
                        Ok(path) => {
                            found.insert(real_path_or_real_parent(&path));
                        }
                        Err(reason) => skipped.push(skip(&file, at, reason.to_string())),
                    }
                }
            }
            Ok(None) => {}
            Err(reason) => skipped.push(skip(&file, String::new(), reason)),
        }
    }
    Ok(Scripts {
        paths: found.into_iter().collect(),
        skipped,
    })
}

fn skip(file: &Path, pointer: String, reason: String) -> Skipped {
    Skipped {
        file: file.to_path_buf(),
        pointer,
        reason,
    }
}

pub fn matches<'a>(value: &'a Value, pointer: &str) -> Vec<(String, &'a Value)> {
    let mut found = vec![(String::new(), value)];
    for token in pointer.split('/').skip(1) {
        let token = token.replace("~1", "/").replace("~0", "~");
        found = found
            .into_iter()
            .flat_map(|(at, value)| children(value, &token, &at))
            .collect();
    }
    found
}

fn children<'a>(value: &'a Value, token: &str, at: &str) -> Vec<(String, &'a Value)> {
    let child_at = |key: &str| format!("{at}/{}", key.replace('~', "~0").replace('/', "~1"));
    match (value, token == ANY) {
        (Value::Object(object), true) => object
            .iter()
            .map(|(key, child)| (child_at(key), child))
            .collect(),
        (Value::Array(items), true) => items
            .iter()
            .enumerate()
            .map(|(index, child)| (child_at(&index.to_string()), child))
            .collect(),
        (Value::Object(object), false) => object
            .get(token)
            .map(|child| (child_at(token), child))
            .into_iter()
            .collect(),
        (Value::Array(items), false) => token
            .parse::<usize>()
            .ok()
            .and_then(|index| items.get(index))
            .map(|child| (child_at(token), child))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

pub fn script_path(value: &Value, home: &Path) -> Result<PathBuf, &'static str> {
    let command = value.as_str().ok_or("The value isn't text.")?;
    let program = command
        .split_whitespace()
        .next()
        .ok_or("The command is empty.")?;
    let path = match program.strip_prefix(HOME_PREFIX) {
        Some(rest) => home.join(rest),
        None if program.starts_with('/') => PathBuf::from(program),
        None => return Err("The command doesn't start with a full path or a ~/ path."),
    };
    let climbs = path
        .components()
        .any(|component| component == Component::ParentDir);
    if climbs {
        Err("The command's path holds `..`.")
    } else {
        Ok(path)
    }
}

fn real_path_or_real_parent(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    match (path.parent().map(fs::canonicalize), path.file_name()) {
        (Some(Ok(parent)), Some(name)) => parent.join(name),
        _ => path.to_path_buf(),
    }
}

fn parse(file: &Path) -> Result<Option<Value>, String> {
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| format!("{} isn't valid JSON: {error}", file.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Can't read {}: {error}", file.display())),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;

    const POINTERS: [&str; 3] = [
        "/statusLine/command",
        "/hooks/*/*/hooks/*/command",
        "/apiKeyHelper",
    ];

    fn protect() -> Protect {
        Protect {
            scripts: BTreeMap::from([(
                "~/.claude/settings.json".to_string(),
                POINTERS.map(String::from).to_vec(),
            )]),
            ..Protect::default()
        }
    }

    fn read_with(home: &Path, settings: &Value) -> Scripts {
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude/settings.json"), settings.to_string()).unwrap();
        let slots = Slots {
            home,
            tmp: Path::new("/t"),
            worktree: Path::new("/w"),
        };
        read(&protect(), &slots).unwrap()
    }

    #[test]
    fn a_wildcard_matches_every_item() {
        let config =
            json!({ "hooks": { "Stop": [{ "hooks": [{ "command": "a" }, { "command": "b" }] }] } });
        let found: Vec<String> = matches(&config, "/hooks/*/*/hooks/*/command")
            .into_iter()
            .map(|(at, _)| at)
            .collect();
        assert_eq!(
            found,
            [
                "/hooks/Stop/0/hooks/0/command",
                "/hooks/Stop/0/hooks/1/command"
            ]
        );
    }

    #[test]
    fn a_plain_pointer_matches_one_value() {
        let config = json!({ "statusLine": { "command": "x" } });
        assert_eq!(matches(&config, "/statusLine/command")[0].1, &json!("x"));
        assert!(matches(&config, "/missing").is_empty());
    }

    #[test]
    fn takes_the_first_word_when_it_is_a_path() {
        let home = Path::new("/Users/a");
        assert_eq!(
            script_path(&json!("~/.claude/statusline.sh --short"), home),
            Ok(PathBuf::from("/Users/a/.claude/statusline.sh"))
        );
        assert_eq!(
            script_path(&json!("/opt/hooks/check.sh"), home),
            Ok(PathBuf::from("/opt/hooks/check.sh"))
        );
    }

    #[test]
    fn skips_a_command_that_doesnt_start_with_a_path() {
        let home = Path::new("/Users/a");
        for command in ["bash ~/x.sh", "$HOME/x.sh", "\"/a b/x.sh\"", "", "/a/../b"] {
            assert!(script_path(&json!(command), home).is_err(), "{command}");
        }
        assert!(script_path(&json!(3), home).is_err());
    }

    #[test]
    fn reads_every_script_the_settings_name() {
        let home = tempfile::tempdir().unwrap();
        let real = home.path().canonicalize().unwrap();
        let scripts = read_with(
            &real,
            &json!({
                "statusLine": { "type": "command", "command": "~/.claude/statusline.sh" },
                "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "~/bin/guard.sh $ARG" }] }] },
                "apiKeyHelper": "node ~/key.js"
            }),
        );
        assert_eq!(
            scripts.paths,
            [
                real.join(".claude/statusline.sh"),
                real.join("bin/guard.sh")
            ]
        );
        assert_eq!(
            scripts.skipped,
            [Skipped {
                file: real.join(".claude/settings.json"),
                pointer: "/apiKeyHelper".to_string(),
                reason: "The command doesn't start with a full path or a ~/ path.".to_string(),
            }]
        );
    }

    #[test]
    fn resolves_a_link_to_its_real_path() {
        let home = tempfile::tempdir().unwrap();
        let real = home.path().canonicalize().unwrap();
        fs::create_dir_all(real.join("dotfiles")).unwrap();
        fs::write(real.join("dotfiles/status.sh"), "").unwrap();
        fs::create_dir_all(real.join(".claude")).unwrap();
        std::os::unix::fs::symlink(
            real.join("dotfiles/status.sh"),
            real.join(".claude/status.sh"),
        )
        .unwrap();
        let scripts = read_with(
            &real,
            &json!({ "statusLine": { "command": "~/.claude/status.sh" } }),
        );
        assert_eq!(scripts.paths, [real.join("dotfiles/status.sh")]);
    }

    #[test]
    fn a_settings_file_that_doesnt_parse_is_listed() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join(".claude")).unwrap();
        fs::write(home.path().join(".claude/settings.json"), "{").unwrap();
        let slots = Slots {
            home: home.path(),
            tmp: Path::new("/t"),
            worktree: Path::new("/w"),
        };
        let scripts = read(&protect(), &slots).unwrap();
        assert!(scripts.paths.is_empty());
        assert_eq!(scripts.skipped.len(), 1);
    }

    #[test]
    fn a_missing_settings_file_has_no_scripts() {
        let home = tempfile::tempdir().unwrap();
        let slots = Slots {
            home: home.path(),
            tmp: Path::new("/t"),
            worktree: Path::new("/w"),
        };
        assert_eq!(read(&protect(), &slots).unwrap(), Scripts::default());
    }
}
