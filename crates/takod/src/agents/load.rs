use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use tako_protocol::agent::AgentSource;
use tako_protocol::storage::{FileCheckResult, FileError};

use super::installed;
use super::profile::{self, Profile};
use super::shipped::ShippedProfile;
use crate::yaml::file_error;

pub const AGENTS_FOLDER: &str = "agents";
const PROFILE_EXTENSION: &str = "yaml";

#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub profile: Profile,
    pub source: AgentSource,
    pub lock: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Loaded {
    Usable(Box<Definition>),
    Broken { source: AgentSource, reason: String },
}

pub type Profiles = BTreeMap<String, Loaded>;

pub fn agents_folder(home: &Path) -> PathBuf {
    home.join(AGENTS_FOLDER)
}

pub fn load(home: &Path, shipped: &[ShippedProfile]) -> Profiles {
    let mut profiles: Profiles = load_installed(home);
    profiles.extend(shipped.iter().filter_map(load_shipped));
    profiles.extend(load_yours(&agents_folder(home)));
    profiles
}

fn load_installed(home: &Path) -> Profiles {
    let agents = installed::read_all(home).into_iter();
    agents
        .map(|agent| {
            let definition = Definition {
                profile: Profile::installed(agent),
                source: AgentSource::Installed,
                lock: None,
            };
            (definition.profile.name.clone(), usable(definition))
        })
        .collect()
}

pub fn shipped_names(shipped: &[ShippedProfile]) -> Vec<String> {
    shipped
        .iter()
        .filter_map(load_shipped)
        .map(|(name, _)| name)
        .collect()
}

fn load_shipped(shipped: &ShippedProfile) -> Option<(String, Loaded)> {
    let path = Path::new(shipped.profile.name);
    let profile = profile::parse(path, shipped.profile.text)
        .inspect_err(|error| tracing::error!(?error, "a shipped agent profile doesn't parse"))
        .ok()?;
    let lock = shipped
        .lock
        .filter(|lock| profile.lock.as_deref() == Some(lock.name))
        .map(|lock| lock.text.as_bytes().to_vec());
    let definition = Definition {
        profile,
        source: AgentSource::Shipped,
        lock,
    };
    Some((definition.profile.name.clone(), usable(definition)))
}

fn load_yours(folder: &Path) -> Profiles {
    let mut by_name: BTreeMap<String, Vec<(PathBuf, Loaded)>> = BTreeMap::new();
    for path in profile_files(folder) {
        let (name, loaded) = load_file(folder, &path);
        by_name.entry(name).or_default().push((path, loaded));
    }
    by_name
        .into_iter()
        .map(|(name, mut files)| {
            let loaded = if files.len() == 1 {
                files.remove(0).1
            } else {
                same_name(&name, &files)
            };
            (name, loaded)
        })
        .collect()
}

fn profile_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_profile_file(path))
        .collect();
    files.sort();
    files
}

fn is_profile_file(path: &Path) -> bool {
    let is_hidden = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.'));
    !is_hidden
        && path
            .extension()
            .is_some_and(|extension| extension == PROFILE_EXTENSION)
        && path.is_file()
}

fn load_file(folder: &Path, path: &Path) -> (String, Loaded) {
    match read_profile(path) {
        Ok(profile) => {
            let name = profile.name.clone();
            (name, with_lock(folder, profile))
        }
        Err(error) => (file_stem(path), broken(describe(&error))),
    }
}

fn read_profile(path: &Path) -> Result<Profile, FileError> {
    let text = fs::read_to_string(path)
        .map_err(|error| file_error(path, format!("Can't read the file: {error}.")))?;
    profile::parse(path, &text)
}

fn with_lock(folder: &Path, profile: Profile) -> Loaded {
    let lock = match &profile.lock {
        None => None,
        Some(lock) => match fs::read(folder.join(lock)) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                return broken(format!(
                    "Can't read the lock file {lock} next to the profile: {error}."
                ));
            }
        },
    };
    usable(Definition {
        profile,
        source: AgentSource::Yours,
        lock,
    })
}

fn same_name(name: &str, files: &[(PathBuf, Loaded)]) -> Loaded {
    let paths: Vec<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
    broken(same_name_reason(name, &paths))
}

fn same_name_reason(name: &str, paths: &[PathBuf]) -> String {
    let names: Vec<String> = paths.iter().map(|path| file_name(path)).collect();
    format!(
        "{} all have the name {name}, so tako uses none of them. Rename all but one.",
        names.join(", ")
    )
}

pub fn check(home: &Path, found: &mut FileCheckResult) {
    let folder = agents_folder(home);
    let mut by_name: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for path in profile_files(&folder) {
        found.checked.push(path.clone());
        match read_profile(&path) {
            Ok(profile) => {
                let name = profile.name.clone();
                if let Loaded::Broken { reason, .. } = with_lock(&folder, profile) {
                    found.errors.push(file_error(&path, reason));
                }
                by_name.entry(name).or_default().push(path);
            }
            Err(error) => found.errors.push(error),
        }
    }
    for (name, paths) in by_name {
        if paths.len() > 1 {
            let reason = same_name_reason(&name, &paths);
            found
                .errors
                .extend(paths.iter().map(|path| file_error(path, reason.clone())));
        }
    }
}

fn usable(definition: Definition) -> Loaded {
    Loaded::Usable(Box::new(definition))
}

fn broken(reason: String) -> Loaded {
    Loaded::Broken {
        source: AgentSource::Yours,
        reason,
    }
}

pub fn describe(error: &FileError) -> String {
    let place = match (error.line, error.column) {
        (Some(line), Some(column)) => format!(", line {line}, column {column}"),
        (Some(line), None) => format!(", line {line}"),
        _ => String::new(),
    };
    format!("{}{place}: {}", file_name(&error.path), error.message)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::profile::Answers;
    use crate::agents::profile::Start;
    use crate::agents::shipped::{SHIPPED, ShippedFile};

    const SHIPPED_TEST: ShippedProfile = ShippedProfile {
        profile: ShippedFile {
            name: "gemini.yaml",
            text: "name: gemini\nstart:\n    command: gemini\n    args: [\"--acp\"]\n",
        },
        lock: None,
    };

    fn home_with(files: &[(&str, &str)]) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(AGENTS_FOLDER)).unwrap();
        for (name, text) in files {
            fs::write(home.path().join(AGENTS_FOLDER).join(name), text).unwrap();
        }
        home
    }

    fn definition(loaded: &Loaded) -> &Definition {
        match loaded {
            Loaded::Usable(definition) => definition,
            Loaded::Broken { reason, .. } => panic!("expected a usable profile, got {reason}"),
        }
    }

    fn reason(loaded: &Loaded) -> &str {
        match loaded {
            Loaded::Broken { reason, .. } => reason,
            Loaded::Usable(definition) => panic!("expected a broken profile, got {definition:?}"),
        }
    }

    #[test]
    fn loads_shipped_profiles() {
        let home = home_with(&[]);
        let profiles = load(home.path(), &[SHIPPED_TEST]);
        assert_eq!(definition(&profiles["gemini"]).source, AgentSource::Shipped);
    }

    #[test]
    fn every_shipped_profile_parses_with_its_lock() {
        let home = home_with(&[]);
        let profiles = load(home.path(), &SHIPPED);
        for name in ["claude-code", "codex"] {
            let definition = definition(&profiles[name]);
            assert!(matches!(definition.profile.start, Start::Npm(_)), "{name}");
            assert!(definition.lock.is_some(), "{name} has no lock");
        }
    }

    #[test]
    fn every_shipped_lock_installs_the_package_with_the_agents_version() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        for (name, loaded) in &profiles {
            let definition = definition(loaded);
            let Start::Npm(npm) = &definition.profile.start else {
                continue;
            };
            let place = npm.agent_version.as_ref().unwrap();
            let lock: serde_json::Value =
                serde_json::from_slice(definition.lock.as_ref().unwrap()).unwrap();
            let package = format!("node_modules/{}", place.package);
            assert!(lock["packages"].get(&package).is_some(), "{name}");
        }
    }

    #[test]
    fn every_shipped_profile_has_a_shown_name() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        let shown: Vec<&str> = profiles
            .values()
            .map(|loaded| definition(loaded).profile.shown_name.as_str())
            .collect();
        assert_eq!(
            shown,
            [
                "Antigravity CLI",
                "Claude Code",
                "Codex",
                "Gemini CLI",
                "GitHub Copilot CLI",
                "OpenCode",
            ]
        );
    }

    #[test]
    fn claude_code_has_deny_and_codex_uses_its_own_sandbox() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        assert!(definition(&profiles["claude-code"]).profile.deny.is_some());
        let codex = &definition(&profiles["codex"]).profile;
        assert!(codex.sandbox.as_ref().unwrap().bot.use_own);
    }

    #[test]
    fn opencode_asks_only_in_modes_that_tako_sends() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        let modes = definition(&profiles["opencode"])
            .profile
            .modes
            .clone()
            .unwrap();
        let agents = &modes.env["OPENCODE_CONFIG_CONTENT"]["agents"];
        for row in [&modes.read_only, &modes.ask, &modes.accept_edits] {
            let value = &row.as_ref().unwrap().value;
            let first = &agents[value]["permissions"][0];
            assert_eq!(first["action"], "*", "{value}");
            assert_ne!(first["effect"], "allow", "{value}");
        }
        assert_eq!(modes.auto_review, None);
    }

    #[test]
    fn an_agent_with_no_mode_for_edits_stays_in_ask_and_tako_allows_them() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        for name in ["antigravity", "gemini", "github-copilot"] {
            let modes = definition(&profiles[name]).profile.modes.clone().unwrap();
            let (ask, edits) = (modes.ask.unwrap(), modes.accept_edits.unwrap());
            assert_eq!(ask.value, edits.value, "{name}");
            assert_eq!(edits.answers(), Answers::AllowEdits, "{name}");
            let read_only = modes.read_only.unwrap();
            assert_eq!(read_only.answers(), Answers::RefuseAll, "{name}");
        }
    }

    #[test]
    fn codex_trusts_the_worktree_on_attach_and_claude_code_prints_a_note() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        let codex = definition(&profiles["codex"])
            .profile
            .attach
            .clone()
            .unwrap();
        assert!(codex.trusted.unwrap().contains("{quoted_worktree}"));
        let claude = definition(&profiles["claude-code"]).profile.attach.clone();
        assert!(claude.unwrap().note.unwrap().contains("Pick Yes"));
    }

    #[test]
    fn claude_code_protects_its_config_and_watches_its_servers() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        let claude = &definition(&profiles["claude-code"]).profile;
        let protect = &claude.sandbox.as_ref().unwrap().bot.protect;
        assert!(protect.paths.contains(&"~/.claude/hooks".to_string()));
        assert_eq!(protect.watch["~/.claude.json"], ["/mcpServers"]);
        assert!(protect.paths.contains(&"~/.claude/local".to_string()));
        let scripts = &protect.scripts["~/.claude/settings.json"];
        assert!(scripts.contains(&"/statusLine/command".to_string()));
        assert_eq!(&protect.scripts["~/.claude/settings.local.json"], scripts);
    }

    #[test]
    fn repo_trust_covers_claude_codes_hook_scripts() {
        let profiles = load(home_with(&[]).path(), &SHIPPED);
        let claude = &definition(&profiles["claude-code"]).profile;
        assert!(claude.repo_config.contains(&".claude/hooks".to_string()));
    }

    #[test]
    fn your_profile_wins_over_a_shipped_one() {
        let home = home_with(&[(
            "mine.yaml",
            "name: gemini\nstart:\n    command: /opt/gemini\n",
        )]);
        let profiles = load(home.path(), &[SHIPPED_TEST]);
        let definition = definition(&profiles["gemini"]);
        assert_eq!(definition.source, AgentSource::Yours);
        assert!(
            matches!(&definition.profile.start, Start::Command(start) if start.command == Path::new("/opt/gemini"))
        );
    }

    #[test]
    fn a_new_profile_needs_no_tako_update() {
        let home = home_with(&[("fake.yaml", "name: fake\nstart:\n    command: /bin/fake\n")]);
        let profiles = load(home.path(), &[]);
        assert_eq!(definition(&profiles["fake"]).source, AgentSource::Yours);
    }

    #[test]
    fn a_broken_file_shows_its_line_and_keeps_the_others() {
        let home = home_with(&[
            ("bad.yaml", "name: bad\nstart: [\n"),
            ("good.yaml", "name: good\nstart:\n    command: good\n"),
        ]);
        let profiles = load(home.path(), &[]);
        assert!(reason(&profiles["bad"]).starts_with("bad.yaml, line"));
        definition(&profiles["good"]);
    }

    #[test]
    fn two_files_with_one_name_are_both_refused() {
        let text = "name: twin\nstart:\n    command: twin\n";
        let home = home_with(&[("a.yaml", text), ("b.yaml", text)]);
        let profiles = load(home.path(), &[]);
        assert!(reason(&profiles["twin"]).starts_with("a.yaml, b.yaml all have the name twin"));
    }

    #[test]
    fn check_lists_each_broken_file_with_its_place() {
        let twin = "name: twin\nstart:\n    command: twin\n";
        let home = home_with(&[
            ("a.yaml", twin),
            ("b.yaml", twin),
            ("bad.yaml", "name: bad\nstart: [\n"),
            ("good.yaml", "name: good\nstart:\n    command: good\n"),
        ]);
        let mut found = FileCheckResult::default();
        check(home.path(), &mut found);
        assert_eq!(found.checked.len(), 4);
        let broken: Vec<String> = found
            .errors
            .iter()
            .map(|error| file_name(&error.path))
            .collect();
        assert_eq!(broken, ["bad.yaml", "a.yaml", "b.yaml"]);
        assert!(found.errors[0].line.is_some());
    }

    #[test]
    fn reads_your_lock_file_next_to_the_profile() {
        let text = "name: npm-agent\nstart:\n    adapter: npm-agent\n    version: 1.0.0\n    sha256: 0000000000000000000000000000000000000000000000000000000000000000\nlock: npm-agent.lock.json\n";
        let home = home_with(&[("npm-agent.yaml", text), ("npm-agent.lock.json", "{}")]);
        let profiles = load(home.path(), &[]);
        assert_eq!(
            definition(&profiles["npm-agent"]).lock.as_deref(),
            Some(&b"{}"[..])
        );
    }

    #[test]
    fn a_missing_lock_file_is_broken() {
        let text = "name: a\nstart:\n    command: a\nlock: gone.json\n";
        let profiles = load(home_with(&[("a.yaml", text)]).path(), &[]);
        assert!(reason(&profiles["a"]).contains("gone.json"));
    }

    #[test]
    fn skips_files_that_are_not_profiles() {
        let home = home_with(&[("notes.md", "name: x"), (".hidden.yaml", "name: y")]);
        assert!(load(home.path(), &[]).is_empty());
    }
}
