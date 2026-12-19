use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::yaml::MAX_YAML_BYTES;

pub const MCP_FILE: &str = ".agents/mcp.json";
pub const TAKO_FOLDER: &str = ".tako";
pub const TAKO_PATHS: [&str; 2] = [MCP_FILE, TAKO_FOLDER];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFile {
    pub path: String,
    pub content: Content,
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentConfig {
    pub agent: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(Vec<u8>),
    Ignored(Ignored),
    Unreadable(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ignored {
    LinkOutside,
    LinkToFolder,
    TooBig,
}

impl Ignored {
    pub fn reason(self) -> &'static str {
        match self {
            Ignored::LinkOutside => "This link points outside the repo. tako ignores it.",
            Ignored::LinkToFolder => {
                "This link points to a folder. tako doesn't check what's in it."
            }
            Ignored::TooBig => "This file is over 1 MiB. tako doesn't read it.",
        }
    }
}

pub fn collect(folder: &Path, agents: &[AgentConfig]) -> Vec<ConfigFile> {
    let Ok(real_folder) = fs::canonicalize(folder) else {
        return Vec::new();
    };
    let mut found = BTreeMap::new();
    for file in tako_files(folder, &real_folder) {
        add(&mut found, file, None);
    }
    for agent in agents {
        for path in &agent.paths {
            let mut files = Vec::new();
            walk(folder, &real_folder, &folder.join(path), &mut files);
            for file in files {
                add(&mut found, file, Some(&agent.agent));
            }
        }
    }
    found.into_values().collect()
}

pub fn is_tako_path(path: &str) -> bool {
    TAKO_PATHS
        .iter()
        .any(|tako_path| Path::new(path).starts_with(tako_path))
}

pub fn is_config_path(folder: &Path, path: &Path, agent_paths: &[String]) -> bool {
    let Ok(inside) = path.strip_prefix(folder) else {
        return false;
    };
    if inside.as_os_str().is_empty() {
        return false;
    }
    TAKO_PATHS
        .iter()
        .map(Path::new)
        .chain(agent_paths.iter().map(Path::new))
        .any(|config| inside.starts_with(config) || config.starts_with(inside))
}

fn tako_files(folder: &Path, real_folder: &Path) -> Vec<ConfigFile> {
    let mut found = Vec::new();
    let mcp = folder.join(MCP_FILE);
    if fs::symlink_metadata(&mcp).is_ok() {
        found.push(read_one(folder, real_folder, &mcp));
    }
    walk(folder, real_folder, &folder.join(TAKO_FOLDER), &mut found);
    found
}

fn add(found: &mut BTreeMap<String, ConfigFile>, file: ConfigFile, agent: Option<&str>) {
    let kept = found.entry(file.path.clone()).or_insert(file);
    if let Some(agent) = agent
        && !kept.agents.iter().any(|known| known == agent)
    {
        kept.agents.push(agent.to_string());
    }
}

fn walk(folder: &Path, real_folder: &Path, path: &Path, found: &mut Vec<ConfigFile>) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return;
    };
    if !metadata.is_dir() {
        found.push(read_one(folder, real_folder, path));
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        found.push(unreadable(folder, path, "tako can't list this folder."));
        return;
    };
    for entry in entries.flatten() {
        walk(folder, real_folder, &entry.path(), found);
    }
}

fn read_one(folder: &Path, real_folder: &Path, path: &Path) -> ConfigFile {
    ConfigFile {
        path: relative(folder, path),
        content: content_of(real_folder, path),
        agents: Vec::new(),
    }
}

fn content_of(real_folder: &Path, path: &Path) -> Content {
    let real = match fs::canonicalize(path) {
        Ok(real) => real,
        Err(_) => return Content::Ignored(Ignored::LinkOutside),
    };
    if !real.starts_with(real_folder) {
        return Content::Ignored(Ignored::LinkOutside);
    }
    match fs::metadata(&real) {
        Ok(metadata) if metadata.is_dir() => Content::Ignored(Ignored::LinkToFolder),
        Ok(metadata) if metadata.len() > MAX_YAML_BYTES as u64 => Content::Ignored(Ignored::TooBig),
        Ok(_) => fs::read(&real).map_or_else(
            |error| Content::Unreadable(error.to_string()),
            Content::Text,
        ),
        Err(error) => Content::Unreadable(error.to_string()),
    }
}

fn unreadable(folder: &Path, path: &Path, reason: &str) -> ConfigFile {
    ConfigFile {
        path: relative(folder, path),
        content: Content::Unreadable(reason.to_string()),
        agents: Vec::new(),
    }
}

fn relative(folder: &Path, path: &Path) -> String {
    path.strip_prefix(folder)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn write(folder: &Path, path: &str, text: &str) {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn paths(found: &[ConfigFile]) -> Vec<&str> {
        found.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn finds_the_mcp_list_and_every_file_in_tako() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".agents/mcp.json", "{}");
        write(repo.path(), ".agents/skills/x/SKILL.md", "skill");
        write(repo.path(), ".tako/permissions.yaml", "allow: []");
        write(
            repo.path(),
            ".tako/bots/triage.md",
            "---\nname: triage\n---\n",
        );
        write(repo.path(), "src/main.rs", "fn main() {}");
        let found = collect(repo.path(), &[]);
        assert_eq!(
            paths(&found),
            [
                ".agents/mcp.json",
                ".tako/bots/triage.md",
                ".tako/permissions.yaml"
            ]
        );
        assert_eq!(found[0].content, Content::Text(b"{}".to_vec()));
    }

    fn claude() -> AgentConfig {
        AgentConfig {
            agent: "claude-code".to_string(),
            paths: vec![
                ".claude/settings.json".to_string(),
                ".mcp.json".to_string(),
                ".claude/agents".to_string(),
            ],
        }
    }

    #[test]
    fn finds_each_agents_repo_config_and_names_the_agent() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".claude/settings.json", "{}");
        write(
            repo.path(),
            ".claude/agents/review.md",
            "---\nname: review\n---\n",
        );
        write(repo.path(), ".claude/rules/style.md", "Use tabs.");
        write(repo.path(), "CLAUDE.md", "# api");
        let found = collect(repo.path(), &[claude()]);
        assert_eq!(
            paths(&found),
            [".claude/agents/review.md", ".claude/settings.json"]
        );
        assert!(found.iter().all(|file| file.agents == ["claude-code"]));
    }

    #[test]
    fn a_file_two_agents_load_is_listed_once_with_both() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".mcp.json", "{}");
        let other = AgentConfig {
            agent: "opencode".to_string(),
            paths: vec![".mcp.json".to_string()],
        };
        let found = collect(repo.path(), &[claude(), other]);
        assert_eq!(paths(&found), [".mcp.json"]);
        assert_eq!(found[0].agents, ["claude-code", "opencode"]);
    }

    #[test]
    fn a_tako_file_has_no_agent() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".agents/mcp.json", "{}");
        write(repo.path(), ".claude/settings.json", "{}");
        let found = collect(repo.path(), &[claude()]);
        assert_eq!(paths(&found), [".agents/mcp.json", ".claude/settings.json"]);
        assert!(found[0].agents.is_empty());
    }

    #[test]
    fn a_change_in_tako_or_an_agents_config_counts() {
        let folder = Path::new("/repos/api");
        let agent_paths = [".claude/settings.json".to_string()];
        let counts = |path: &str| is_config_path(folder, &folder.join(path), &agent_paths);
        assert!(counts(".tako/bots/a.md"));
        assert!(counts(".agents/mcp.json"));
        assert!(counts(".agents"));
        assert!(counts(".claude/settings.json"));
        assert!(counts(".claude"));
        assert!(!counts(".claude/rules/style.md"));
        assert!(!counts(".agents/skills/a/SKILL.md"));
        assert!(!counts("src/main.rs"));
        assert!(!is_config_path(folder, folder, &agent_paths));
    }

    #[test]
    fn a_repo_with_no_config_has_no_files() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), "README.md", "# api");
        assert!(collect(repo.path(), &[]).is_empty());
    }

    #[test]
    fn ignores_a_link_out_of_the_repo() {
        let repo = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "evil.yaml", "run: steal");
        fs::create_dir_all(repo.path().join(".tako")).unwrap();
        symlink(
            outside.path().join("evil.yaml"),
            repo.path().join(".tako/evil.yaml"),
        )
        .unwrap();
        let found = collect(repo.path(), &[]);
        assert_eq!(found[0].content, Content::Ignored(Ignored::LinkOutside));
    }

    #[test]
    fn ignores_an_agents_folder_that_links_out_of_the_repo() {
        let repo = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "mcp.json", "{}");
        symlink(outside.path(), repo.path().join(".agents")).unwrap();
        let found = collect(repo.path(), &[]);
        assert_eq!(found[0].content, Content::Ignored(Ignored::LinkOutside));
    }

    #[test]
    fn reads_a_link_to_a_file_inside_the_repo() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), "shared/rules.yaml", "allow: []");
        fs::create_dir_all(repo.path().join(".tako")).unwrap();
        symlink(
            repo.path().join("shared/rules.yaml"),
            repo.path().join(".tako/permissions.yaml"),
        )
        .unwrap();
        let found = collect(repo.path(), &[]);
        assert_eq!(found[0].content, Content::Text(b"allow: []".to_vec()));
    }

    #[test]
    fn doesnt_read_a_file_over_one_mebibyte() {
        let repo = tempfile::tempdir().unwrap();
        write(
            repo.path(),
            ".tako/big.yaml",
            &"a".repeat(MAX_YAML_BYTES + 1),
        );
        let found = collect(repo.path(), &[]);
        assert_eq!(found[0].content, Content::Ignored(Ignored::TooBig));
    }
}
