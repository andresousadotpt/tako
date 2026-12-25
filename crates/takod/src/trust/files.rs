use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use tako_protocol::repo_or_folder::RepoOrFolder;

use super::links::{self, OutsideLink};
use crate::yaml::MAX_YAML_BYTES;

pub const MCP_FILE: &str = ".agents/mcp.json";
pub const TAKO_FOLDER: &str = ".tako";
pub const TAKO_PATHS: [&str; 2] = [MCP_FILE, TAKO_FOLDER];
pub const MAX_ENTRIES: usize = 10_000;
pub const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
pub const TOO_BIG_TO_SHOW: &str =
    "This file is over 1 MiB, so tako can't show it. When it changes, tako asks again.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFile {
    pub path: String,
    pub content: Content,
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentConfig {
    pub shown_name: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(Vec<u8>),
    Big { hash: String },
    OutsideLink(OutsideLink),
    Ignored(Ignored),
    Unreadable(Unreadable),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ignored {
    LinkLoop,
    NotAFile,
}

impl Ignored {
    pub fn reason(self) -> &'static str {
        match self {
            Ignored::LinkLoop => {
                "This link points to a folder that holds it. tako doesn't follow it again."
            }
            Ignored::NotAFile => "This isn't a regular file. tako doesn't read it.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
    MovedOut,
    TooManyFiles,
    Because(String),
}

impl Unreadable {
    pub fn reason(&self, own: RepoOrFolder) -> String {
        let own = own.word();
        match self {
            Unreadable::MovedOut => format!("It moved out of the {own} while tako checked it."),
            Unreadable::TooManyFiles => format!(
                "The {own}'s config has over {MAX_ENTRIES} files and folders. tako stops here and can't check the rest."
            ),
            Unreadable::Because(reason) => reason.clone(),
        }
    }
}

impl From<&str> for Unreadable {
    fn from(reason: &str) -> Unreadable {
        Unreadable::Because(reason.to_string())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<ConfigFile>,
    pub linked: Vec<PathBuf>,
}

pub fn collect(home: &Path, folder: &Path, agents: &[AgentConfig]) -> Found {
    if holds_takos_home(folder, home) {
        collect_with(folder, agents, |walker| walker.mcp_list())
    } else {
        collect_with(folder, agents, tako_files)
    }
}

fn holds_takos_home(folder: &Path, home: &Path) -> bool {
    let takos_home = fs::canonicalize(home).ok();
    takos_home.is_some() && takos_home == fs::canonicalize(folder.join(TAKO_FOLDER)).ok()
}

pub fn collect_agents_only(folder: &Path, agents: &[AgentConfig]) -> Found {
    collect_with(folder, agents, |_| Vec::new())
}

fn collect_with(
    folder: &Path,
    agents: &[AgentConfig],
    takos: impl FnOnce(&mut Walker) -> Vec<ConfigFile>,
) -> Found {
    let Ok(real_folder) = fs::canonicalize(folder) else {
        return Found::default();
    };
    let mut walker = Walker::new(folder, &real_folder);
    let mut found = BTreeMap::new();
    for file in takos(&mut walker) {
        add(&mut found, file, None);
    }
    for agent in agents {
        for path in &agent.paths {
            for file in walker.walk_from(&folder.join(path)) {
                add(&mut found, file, Some(&agent.shown_name));
            }
        }
    }
    Found {
        files: found.into_values().collect(),
        linked: walker.linked.into_iter().collect(),
    }
}

pub fn is_tako_path(path: &str) -> bool {
    TAKO_PATHS
        .iter()
        .any(|tako_path| Path::new(path).starts_with(tako_path))
}

pub fn agents_that_load(path: &str, agents: &[AgentConfig]) -> Vec<String> {
    agents
        .iter()
        .filter(|agent| agent.loads(path))
        .map(|agent| agent.shown_name.clone())
        .collect()
}

impl AgentConfig {
    pub fn loads(&self, path: &str) -> bool {
        self.paths.iter().any(|config| {
            Path::new(path).starts_with(config) || Path::new(config).starts_with(path)
        })
    }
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

pub fn is_linked_path(folder: &Path, path: &Path, linked: &[PathBuf]) -> bool {
    path != folder
        && linked
            .iter()
            .any(|target| path.starts_with(target) || target.starts_with(path))
}

fn tako_files(walker: &mut Walker) -> Vec<ConfigFile> {
    let mut found = walker.mcp_list();
    found.extend(walker.walk_from(&walker.folder.join(TAKO_FOLDER)));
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

struct Walker<'a> {
    folder: &'a Path,
    real_folder: &'a Path,
    entries: usize,
    bytes_left: u64,
    linked: BTreeSet<PathBuf>,
}

impl<'a> Walker<'a> {
    fn new(folder: &'a Path, real_folder: &'a Path) -> Walker<'a> {
        Walker {
            folder,
            real_folder,
            entries: 0,
            bytes_left: MAX_TOTAL_BYTES,
            linked: BTreeSet::new(),
        }
    }

    fn walk_from(&mut self, path: &Path) -> Vec<ConfigFile> {
        let mut found = Vec::new();
        let mut open_folders = Vec::new();
        let outside_link = self.first_outside_link(path);
        let start = outside_link.as_deref().unwrap_or(path);
        self.walk(start, &mut open_folders, &mut found);
        found
    }

    fn mcp_list(&mut self) -> Vec<ConfigFile> {
        let path = self.folder.join(MCP_FILE);
        if self.first_outside_link(&path).is_some() {
            return self.walk_from(&path);
        }
        let is_there = fs::symlink_metadata(&path).is_ok();
        is_there.then(|| self.read_one(&path)).into_iter().collect()
    }

    fn first_outside_link(&self, path: &Path) -> Option<PathBuf> {
        let (place, _) = links::first_outside_link(self.folder, self.real_folder, path)?;
        Some(place)
    }

    fn walk(&mut self, path: &Path, open_folders: &mut Vec<PathBuf>, found: &mut Vec<ConfigFile>) {
        let Ok(metadata) = fs::symlink_metadata(path) else {
            return;
        };
        if self.is_full() {
            return;
        }
        self.entries += 1;
        if self.is_full() {
            found.push(self.unreadable(path, Unreadable::TooManyFiles));
        } else if path.to_str().is_none() {
            found.push(self.unreadable(path, "tako can't read this name."));
        } else if metadata.is_dir() {
            self.walk_folder(path, open_folders, found);
        } else if let Some(link) = OutsideLink::at(path, self.real_folder) {
            self.watch_the_way(path);
            found.push(self.config_file(path, Content::OutsideLink(link)));
        } else if metadata.is_symlink() && fs::metadata(path).is_ok_and(|target| target.is_dir()) {
            self.follow(path, open_folders, found);
        } else {
            found.push(self.read_one(path));
        }
    }

    fn follow(
        &mut self,
        link: &Path,
        open_folders: &mut Vec<PathBuf>,
        found: &mut Vec<ConfigFile>,
    ) {
        let Ok(target) = fs::canonicalize(link) else {
            found.push(self.unreadable(link, "tako can't find where this link goes."));
            return;
        };
        if is_loop(link, &target, open_folders) {
            found.push(self.config_file(link, Content::Ignored(Ignored::LinkLoop)));
        } else {
            self.linked.insert(target);
            self.walk_folder(link, open_folders, found);
        }
    }

    fn watch_the_way(&mut self, link: &Path) {
        let inside = link.strip_prefix(self.folder).unwrap_or(link);
        let places = links::places_on_the_way(&self.real_folder.join(inside));
        let in_the_repo = places
            .into_iter()
            .filter(|place| place.starts_with(self.real_folder));
        self.linked.extend(in_the_repo);
    }

    fn walk_folder(
        &mut self,
        path: &Path,
        open_folders: &mut Vec<PathBuf>,
        found: &mut Vec<ConfigFile>,
    ) {
        let Ok(real) = fs::canonicalize(path) else {
            found.push(self.unreadable(path, "tako can't find where this folder is."));
            return;
        };
        if !real.starts_with(self.real_folder) {
            found.push(self.unreadable(path, Unreadable::MovedOut));
            return;
        }
        let Ok(entries) = fs::read_dir(path) else {
            found.push(self.unreadable(path, "tako can't list this folder."));
            return;
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        children.sort();
        open_folders.push(real);
        for child in children {
            self.walk(&child, open_folders, found);
        }
        open_folders.pop();
    }

    fn is_full(&self) -> bool {
        self.entries > MAX_ENTRIES
    }

    fn read_one(&mut self, path: &Path) -> ConfigFile {
        let content = self.content_of(path);
        self.config_file(path, content)
    }

    fn content_of(&mut self, path: &Path) -> Content {
        let real = match fs::canonicalize(path) {
            Ok(real) => real,
            Err(error) => return unreadable(error),
        };
        if !real.starts_with(self.real_folder) {
            return Content::Unreadable(Unreadable::MovedOut);
        }
        match fs::metadata(&real) {
            Ok(metadata) if !metadata.is_file() => Content::Ignored(Ignored::NotAFile),
            Ok(_) => self.read(&real).unwrap_or_else(unreadable),
            Err(error) => unreadable(error),
        }
    }

    fn read(&mut self, path: &Path) -> io::Result<Content> {
        let mut file = File::open(path)?.take(self.bytes_left + 1);
        let mut start = Vec::new();
        file.by_ref()
            .take(MAX_YAML_BYTES as u64 + 1)
            .read_to_end(&mut start)?;
        if start.len() <= MAX_YAML_BYTES {
            return Ok(self.fits(start.len() as u64, Content::Text(start)));
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(&start).update_reader(file)?;
        let hash = hasher.finalize().to_hex().to_string();
        Ok(self.fits(hasher.count(), Content::Big { hash }))
    }

    fn fits(&mut self, length: u64, content: Content) -> Content {
        match self.bytes_left.checked_sub(length) {
            Some(left) => {
                self.bytes_left = left;
                content
            }
            None => {
                self.bytes_left = 0;
                Content::Unreadable(too_many_bytes())
            }
        }
    }

    fn unreadable(&self, path: &Path, why: impl Into<Unreadable>) -> ConfigFile {
        self.config_file(path, Content::Unreadable(why.into()))
    }

    fn config_file(&self, path: &Path, content: Content) -> ConfigFile {
        ConfigFile {
            path: relative(self.folder, path),
            content,
            agents: Vec::new(),
        }
    }
}

fn is_loop(link: &Path, target: &Path, open_folders: &[PathBuf]) -> bool {
    let holder = link
        .parent()
        .and_then(|parent| fs::canonicalize(parent).ok());
    holder
        .iter()
        .chain(open_folders)
        .any(|folder| folder.starts_with(target))
}

fn too_many_bytes() -> Unreadable {
    Unreadable::Because(format!(
        "The config is over {} GiB together. tako stops here and can't check the rest.",
        MAX_TOTAL_BYTES / (1024 * 1024 * 1024)
    ))
}

fn unreadable(error: io::Error) -> Content {
    Content::Unreadable(Unreadable::Because(error.to_string()))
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

    fn collect(folder: &Path, agents: &[AgentConfig]) -> Found {
        super::collect(Path::new("/no/takos/home"), folder, agents)
    }

    #[test]
    fn your_home_folder_doesnt_count_takos_own_files() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join(".tako")).unwrap();
        fs::create_dir_all(home.path().join(".agents")).unwrap();
        fs::write(home.path().join(".tako/settings.yaml"), "").unwrap();
        fs::write(home.path().join(MCP_FILE), "{}").unwrap();
        let paths = |found: Found| -> Vec<String> {
            found.files.into_iter().map(|file| file.path).collect()
        };
        let takos_home = home.path().join(".tako");
        let yours = super::collect(&takos_home, home.path(), &[]);
        assert_eq!(paths(yours), [MCP_FILE]);
        let another = paths(collect(home.path(), &[]));
        assert_eq!(another, [MCP_FILE, ".tako/settings.yaml"]);
    }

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
        let found = collect(repo.path(), &[]).files;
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
            shown_name: "claude-code".to_string(),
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
        let found = collect(repo.path(), &[claude()]).files;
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
            shown_name: "opencode".to_string(),
            paths: vec![".mcp.json".to_string()],
        };
        let found = collect(repo.path(), &[claude(), other]).files;
        assert_eq!(paths(&found), [".mcp.json"]);
        assert_eq!(found[0].agents, ["claude-code", "opencode"]);
    }

    #[test]
    fn a_tako_file_has_no_agent() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".agents/mcp.json", "{}");
        write(repo.path(), ".claude/settings.json", "{}");
        let found = collect(repo.path(), &[claude()]).files;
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
        assert!(collect(repo.path(), &[]).files.is_empty());
    }

    fn outside_link(file: &ConfigFile) -> &OutsideLink {
        match &file.content {
            Content::OutsideLink(link) => link,
            other => panic!("not a link out of the repo: {other:?}"),
        }
    }

    #[test]
    fn lists_a_file_that_links_out_of_the_repo_by_its_target() {
        let repo = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "rules.yaml", "allow: []");
        fs::create_dir_all(repo.path().join(".tako")).unwrap();
        let target = outside.path().join("rules.yaml");
        symlink(&target, repo.path().join(".tako/permissions.yaml")).unwrap();
        let found = collect(repo.path(), &[]).files;
        let link = outside_link(&found[0]);
        assert_eq!(link.target, target);
        assert_eq!(link.real, fs::canonicalize(&target).ok());
    }

    #[test]
    fn a_folder_on_the_way_that_links_out_of_the_repo_is_listed_itself() {
        let repo = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), repo.path().join(".agents")).unwrap();
        symlink(outside.path(), repo.path().join(".claude")).unwrap();
        let found = collect(repo.path(), &[claude()]).files;
        assert_eq!(paths(&found), [".agents", ".claude"]);
        assert!(found[0].agents.is_empty());
        assert_eq!(found[1].agents, ["claude-code"]);
        assert_eq!(agents_that_load(".claude", &[claude()]), ["claude-code"]);
    }

    #[test]
    fn a_broken_link_is_listed() {
        let repo = tempfile::tempdir().unwrap();
        link_skills_to(repo.path(), Path::new("../skills"));
        let found = collect(repo.path(), &[skills()]);
        assert_eq!(paths(&found.files), [".claude/skills"]);
        assert_eq!(outside_link(&found.files[0]).real, None);
        let real = fs::canonicalize(repo.path()).unwrap();
        assert_eq!(
            found.linked,
            [real.join(".claude/skills"), real.join("skills")]
        );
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
        let found = collect(repo.path(), &[]).files;
        assert_eq!(found[0].content, Content::Text(b"allow: []".to_vec()));
    }

    fn skills() -> AgentConfig {
        AgentConfig {
            shown_name: "claude-code".to_string(),
            paths: vec![".claude/skills".to_string()],
        }
    }

    fn link_skills_to(repo: &Path, target: &Path) {
        fs::create_dir_all(repo.join(".claude")).unwrap();
        symlink(target, repo.join(".claude/skills")).unwrap();
    }

    #[test]
    fn reads_the_files_behind_a_link_to_a_folder_in_the_repo() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".agents/skills/review/SKILL.md", "review");
        link_skills_to(repo.path(), Path::new("../.agents/skills"));
        let found = collect(repo.path(), &[skills()]);
        assert_eq!(paths(&found.files), [".claude/skills/review/SKILL.md"]);
        assert_eq!(found.files[0].content, Content::Text(b"review".to_vec()));
        let target = fs::canonicalize(repo.path().join(".agents/skills")).unwrap();
        assert_eq!(found.linked, [target]);
    }

    #[test]
    fn doesnt_look_behind_a_link_to_a_folder_out_of_the_repo() {
        let repo = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "review/SKILL.md", "review");
        symlink(outside.path(), repo.path().join("shared")).unwrap();
        link_skills_to(repo.path(), Path::new("../shared"));
        let before = collect(repo.path(), &[skills()]);
        write(outside.path(), "review/SKILL.md", "review it all");
        let after = collect(repo.path(), &[skills()]);
        assert_eq!(paths(&before.files), [".claude/skills"]);
        assert_eq!(
            outside_link(&before.files[0]).target,
            Path::new("../shared")
        );
        assert_eq!(before, after);
        let real = fs::canonicalize(repo.path()).unwrap();
        assert_eq!(
            before.linked,
            [real.join(".claude/skills"), real.join("shared")]
        );
    }

    #[test]
    fn stops_at_a_link_to_a_folder_that_holds_it() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".claude/skills/review/SKILL.md", "review");
        symlink("..", repo.path().join(".claude/skills/review/up")).unwrap();
        let found = collect(repo.path(), &[skills()]);
        assert_eq!(
            paths(&found.files),
            [".claude/skills/review/SKILL.md", ".claude/skills/review/up"]
        );
        assert_eq!(found.files[1].content, Content::Ignored(Ignored::LinkLoop));
    }

    #[test]
    fn stops_at_two_links_that_point_at_each_other() {
        let repo = tempfile::tempdir().unwrap();
        fs::create_dir_all(repo.path().join("a")).unwrap();
        fs::create_dir_all(repo.path().join("b")).unwrap();
        symlink("../b", repo.path().join("a/to-b")).unwrap();
        symlink("../a", repo.path().join("b/to-a")).unwrap();
        link_skills_to(repo.path(), Path::new("../a"));
        let found = collect(repo.path(), &[skills()]);
        assert_eq!(paths(&found.files), [".claude/skills/to-b/to-a"]);
        assert_eq!(found.files[0].content, Content::Ignored(Ignored::LinkLoop));
    }

    #[test]
    fn stops_after_the_most_files_and_folders_and_says_so() {
        let repo = tempfile::tempdir().unwrap();
        fs::create_dir_all(repo.path().join(".claude/skills")).unwrap();
        for index in 0..=MAX_ENTRIES {
            fs::write(
                repo.path().join(format!(".claude/skills/{index:05}.md")),
                "",
            )
            .unwrap();
        }
        let found = collect(repo.path(), &[skills()]);
        assert_eq!(found.files.len(), MAX_ENTRIES);
        assert!(matches!(
            found.files.last().unwrap().content,
            Content::Unreadable(_)
        ));
    }

    #[test]
    fn doesnt_read_a_file_that_isnt_regular() {
        let repo = tempfile::tempdir().unwrap();
        fs::create_dir_all(repo.path().join(".tako")).unwrap();
        let fifo = repo.path().join(".tako/pipe.yaml");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(made.success());
        let found = collect(repo.path(), &[]).files;
        assert_eq!(found[0].content, Content::Ignored(Ignored::NotAFile));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_name_that_isnt_utf8_keeps_the_repo_untrusted() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let repo = tempfile::tempdir().unwrap();
        fs::create_dir_all(repo.path().join(".tako")).unwrap();
        let name = OsStr::from_bytes(b"bot\xff.md");
        fs::write(repo.path().join(".tako").join(name), "x").unwrap();
        let found = collect(repo.path(), &[]).files;
        assert!(matches!(found[0].content, Content::Unreadable(_)));
    }

    fn big_text(last: char) -> String {
        "a".repeat(3 * MAX_YAML_BYTES) + &last.to_string()
    }

    #[test]
    fn hashes_all_of_a_file_over_one_mebibyte() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), ".claude/skills/data.txt", &big_text('b'));
        let found = collect(repo.path(), &[skills()]).files;
        let hash = blake3::hash(big_text('b').as_bytes()).to_hex().to_string();
        assert_eq!(found[0].content, Content::Big { hash });
        write(repo.path(), ".claude/skills/data.txt", &big_text('c'));
        let changed = collect(repo.path(), &[skills()]).files;
        assert_ne!(found[0].content, changed[0].content);
    }

    #[test]
    fn a_file_of_one_mebibyte_is_still_text() {
        let repo = tempfile::tempdir().unwrap();
        let text = "a".repeat(MAX_YAML_BYTES);
        write(repo.path(), ".claude/skills/data.txt", &text);
        let found = collect(repo.path(), &[skills()]).files;
        assert_eq!(found[0].content, Content::Text(text.into_bytes()));
    }

    #[test]
    fn stops_after_the_most_bytes_and_says_so() {
        let repo = tempfile::tempdir().unwrap();
        write(repo.path(), "a.txt", "aaaa");
        write(repo.path(), "b.txt", "bbbb");
        let real = fs::canonicalize(repo.path()).unwrap();
        let mut walker = Walker::new(repo.path(), &real);
        walker.bytes_left = 6;
        let first = walker.read_one(&repo.path().join("a.txt"));
        let second = walker.read_one(&repo.path().join("b.txt"));
        assert_eq!(first.content, Content::Text(b"aaaa".to_vec()));
        assert_eq!(second.content, Content::Unreadable(too_many_bytes()));
    }

    #[test]
    fn an_arms_worktree_gives_only_the_agents_files() {
        let worktree = tempfile::tempdir().unwrap();
        write(worktree.path(), ".agents/mcp.json", "{}");
        write(worktree.path(), ".tako/permissions.yaml", "allow: []");
        write(worktree.path(), ".claude/settings.json", "{}");
        let found = collect_agents_only(worktree.path(), &[claude()]).files;
        assert_eq!(paths(&found), [".claude/settings.json"]);
    }

    #[test]
    fn names_each_agent_that_loads_a_path() {
        let agents = [claude(), skills()];
        assert_eq!(
            agents_that_load(".claude/agents/review.md", &agents),
            ["claude-code"]
        );
        assert!(agents_that_load(".tako/permissions.yaml", &agents).is_empty());
        assert!(agents_that_load(".claude/agents-old/a.md", &agents).is_empty());
    }
}
