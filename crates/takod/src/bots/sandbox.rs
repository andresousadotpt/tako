use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tako_platform::sandbox::{Outside, PathRule, SandboxPolicy, device_writes};

use super::paths::{self, Slots, TMP_SLOT};
use crate::agents::profile::BotNeeds;
use crate::sandbox_rules::{
    PROFILE_FILE, TMP_FOLDER, hidden, metadata_folders, takods_socket, temp_env,
};

pub const MCP_PROFILE_FILE: &str = "mcp-sandbox.sb";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotFolders {
    pub home: PathBuf,
    pub tako_home: PathBuf,
    pub worktree: PathBuf,
    pub memory: PathBuf,
    pub adapter: Option<PathBuf>,
    pub arm_temp: PathBuf,
}

impl BotFolders {
    pub fn tmp(&self) -> PathBuf {
        self.arm_temp.join(TMP_FOLDER)
    }
}

pub fn bot_policy(
    needs: &BotNeeds,
    folders: &BotFolders,
    scripts: &[PathBuf],
) -> Result<SandboxPolicy, String> {
    let tmp = folders.tmp();
    let slots = Slots {
        home: &folders.home,
        tmp: &tmp,
        worktree: &folders.worktree,
    };
    let mut writes = own_writes(folders);
    writes.extend(paths::rules(&needs.writes, &slots)?);
    let mut protected = paths::rules(&needs.protect.paths, &slots)?;
    protected.extend(scripts.iter().cloned().map(PathRule::File));
    let readable = readable(folders);
    Ok(SandboxPolicy {
        profile_file: folders.arm_temp.join(PROFILE_FILE),
        writes,
        never_links: Vec::new(),
        protect: with_parents(protected, &folders.home),
        except: paths::rules(&needs.protect.except, &slots)?,
        hidden: hidden(&folders.home, &folders.tako_home),
        hidden_names: Vec::new(),
        folders: metadata_folders(&folders.tako_home, &readable),
        readable,
        blocked_sockets: vec![takods_socket(&folders.tako_home)],
        outside: Outside::Open,
        env: bot_env(needs, &tmp),
    })
}

pub fn mcp_server_policy(folders: &BotFolders) -> SandboxPolicy {
    let tmp = folders.tmp();
    let mut writes = vec![PathRule::Folder(tmp.clone())];
    writes.extend(device_writes());
    SandboxPolicy {
        profile_file: folders.arm_temp.join(MCP_PROFILE_FILE),
        writes,
        hidden: hidden(&folders.home, &folders.tako_home),
        blocked_sockets: vec![takods_socket(&folders.tako_home)],
        env: temp_env(&tmp),
        ..SandboxPolicy::default()
    }
}

fn own_writes(folders: &BotFolders) -> Vec<PathRule> {
    let mut writes = vec![
        PathRule::Folder(folders.worktree.clone()),
        PathRule::Folder(folders.memory.clone()),
        PathRule::Folder(folders.tmp()),
    ];
    writes.extend(device_writes());
    writes
}

fn with_parents(protected: Vec<PathRule>, home: &Path) -> Vec<PathRule> {
    let parents: BTreeSet<PathBuf> = protected
        .iter()
        .flat_map(|rule| rule.path().ancestors().skip(1))
        .filter(|parent| parent.starts_with(home) && *parent != home)
        .map(Path::to_path_buf)
        .collect();
    let mut rules = protected;
    rules.extend(parents.into_iter().map(PathRule::File));
    rules
}

fn readable(folders: &BotFolders) -> Vec<PathBuf> {
    folders
        .adapter
        .iter()
        .chain([&folders.worktree, &folders.memory])
        .cloned()
        .collect()
}

fn bot_env(needs: &BotNeeds, tmp: &Path) -> Vec<(String, String)> {
    let tmp_text = tmp.to_string_lossy();
    let mut env = temp_env(tmp);
    env.extend(
        needs
            .env
            .iter()
            .map(|(name, value)| (name.clone(), value.replace(TMP_SLOT, &tmp_text))),
    );
    env
}

#[cfg(test)]
pub mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use tako_platform::sandbox::terminal_devices;

    use crate::agents::profile::Protect;

    const TAKO: &str = "/Users/example/.tako";
    const WORKTREE: &str = "/Users/example/.tako/worktrees/r1/s1/bot";
    const TMP: &str = "/private/var/t/tako/arms/bot-1/tmp";

    pub fn folders() -> BotFolders {
        BotFolders {
            home: PathBuf::from("/Users/example"),
            tako_home: PathBuf::from(TAKO),
            worktree: PathBuf::from(WORKTREE),
            memory: PathBuf::from("/Users/example/.tako/memory/bot"),
            adapter: Some(PathBuf::from(
                "/Users/example/.tako/adapters/claude-agent-acp-0.118.1",
            )),
            arm_temp: PathBuf::from("/private/var/t/tako/arms/bot-1"),
        }
    }

    pub fn claude_code() -> BotNeeds {
        let strings = |texts: &[&str]| texts.iter().map(ToString::to_string).collect();
        BotNeeds {
            writes: strings(&["~/.claude", "~/.claude.json*"]),
            env: BTreeMap::from([("CLAUDE_CODE_TMPDIR".to_string(), "{tmp}".to_string())]),
            protect: Protect {
                paths: strings(&["~/.claude/hooks", "~/.claude/projects"]),
                except: strings(&["~/.claude/projects/{worktree_dashed}"]),
                ..Protect::default()
            },
            ..BotNeeds::default()
        }
    }

    fn folder(path: &str) -> PathRule {
        PathRule::Folder(PathBuf::from(path))
    }

    #[test]
    fn writes_go_to_the_bots_folders_then_the_agents() {
        let policy = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        let mut expected = vec![
            folder(WORKTREE),
            folder("/Users/example/.tako/memory/bot"),
            folder(TMP),
        ];
        expected.extend(device_writes());
        expected.push(folder("/Users/example/.claude"));
        expected.push(PathRule::Prefix(PathBuf::from(
            "/Users/example/.claude.json",
        )));
        assert_eq!(policy.writes, expected);
    }

    #[test]
    fn protect_also_keeps_each_agent_folder_in_place() {
        let policy = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        assert_eq!(
            policy.protect,
            [
                folder("/Users/example/.claude/hooks"),
                folder("/Users/example/.claude/projects"),
                PathRule::File(PathBuf::from("/Users/example/.claude")),
            ]
        );
    }

    #[test]
    fn protects_each_script_and_the_folders_above_it() {
        let script = PathBuf::from("/Users/example/bin/status/line.sh");
        let policy = bot_policy(&claude_code(), &folders(), std::slice::from_ref(&script)).unwrap();
        assert!(policy.protect.contains(&PathRule::File(script)));
        assert!(
            policy
                .protect
                .contains(&PathRule::File(PathBuf::from("/Users/example/bin/status")))
        );
        assert!(
            policy
                .protect
                .contains(&PathRule::File(PathBuf::from("/Users/example/bin")))
        );
    }

    #[test]
    fn except_lets_the_bot_write_only_its_own_memory_folder() {
        let policy = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        assert_eq!(
            policy.except,
            [folder(
                "/Users/example/.claude/projects/-Users-example--tako-worktrees-r1-s1-bot"
            )]
        );
    }

    #[test]
    fn hides_your_keys_terminals_and_tako_but_not_the_bots_own_folders() {
        let policy = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        assert_eq!(
            policy.hidden,
            [
                folder("/Users/example/.ssh"),
                folder("/Users/example/.aws"),
                folder("/Users/example/.config/gh"),
                folder("/Users/example/.config/glab-cli"),
                folder("/Users/example/Library/Application Support/glab-cli"),
                folder("/Users/example/.gnupg"),
                PathRule::File(PathBuf::from("/Users/example/.cargo/credentials.toml")),
                PathRule::File(PathBuf::from("/Users/example/.cargo/credentials")),
                folder(TAKO),
                PathRule::Prefix(PathBuf::from("/dev/ttys")),
            ]
        );
        assert_eq!(
            policy.readable,
            [
                "/Users/example/.tako/adapters/claude-agent-acp-0.118.1",
                WORKTREE,
                "/Users/example/.tako/memory/bot",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn blocks_takods_socket_for_a_bot_and_its_mcp_servers() {
        let socket = [PathBuf::from("/Users/example/.tako/takod.sock")];
        let bot = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        assert_eq!(bot.blocked_sockets, socket);
        assert_eq!(mcp_server_policy(&folders()).blocked_sockets, socket);
    }

    #[test]
    fn lists_every_folder_between_tako_and_each_readable_path() {
        let policy = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        assert_eq!(
            policy.folders,
            [
                TAKO,
                "/Users/example/.tako/adapters",
                "/Users/example/.tako/memory",
                "/Users/example/.tako/worktrees",
                "/Users/example/.tako/worktrees/r1",
                "/Users/example/.tako/worktrees/r1/s1",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn sets_the_temp_folder_then_the_agents_env() {
        let policy = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        assert_eq!(
            policy.env,
            [
                ("TMPDIR", TMP.to_string()),
                ("TMPPREFIX", format!("{TMP}/zsh")),
                ("CLAUDE_CODE_TMPDIR", TMP.to_string()),
            ]
            .map(|(name, value)| (name.to_string(), value))
        );
    }

    #[test]
    fn the_profile_file_sits_next_to_the_bots_temp_folder() {
        let policy = bot_policy(&claude_code(), &folders(), &[]).unwrap();
        assert_eq!(
            policy.profile_file,
            PathBuf::from("/private/var/t/tako/arms/bot-1/sandbox.sb")
        );
        assert!(!policy.profile_file.starts_with(folders().tmp()));
    }

    #[test]
    fn a_bad_agent_path_is_an_error() {
        let mut needs = claude_code();
        needs.writes.push(".codex".to_string());
        assert!(bot_policy(&needs, &folders(), &[]).is_err());
    }

    #[test]
    fn an_mcp_server_writes_only_to_temp_and_reads_no_keys() {
        let policy = mcp_server_policy(&folders());
        let mut writes = vec![folder(TMP)];
        writes.extend(device_writes());
        assert_eq!(policy.writes, writes);
        assert!(policy.hidden.contains(&folder("/Users/example/.ssh")));
        assert!(policy.hidden.contains(&terminal_devices()));
        assert!(policy.readable.is_empty());
        assert!(policy.protect.is_empty());
    }
}

#[cfg(all(test, target_os = "macos"))]
mod golden {
    use std::path::Path;

    use tako_platform::sandbox::render;

    use super::bot_policy;
    use super::tests::folders;
    use crate::agents::profile::parse;

    const PROFILE: &str = include_str!("../../agents/claude-code.yaml");
    const GOLDEN: &str = include_str!("claude-code-bot.golden");

    #[test]
    fn a_claude_code_bot_renders_its_golden_profile() {
        let profile = parse(Path::new("claude-code.yaml"), PROFILE).unwrap();
        let policy = bot_policy(&profile.sandbox.unwrap().bot, &folders(), &[]).unwrap();
        let rendered = render(&policy).unwrap();
        let params: Vec<String> = rendered
            .params
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let actual = format!("{}\n{}\n", rendered.text, params.join("\n"));
        assert_eq!(actual, GOLDEN);
    }
}
