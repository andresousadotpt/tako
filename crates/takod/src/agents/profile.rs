use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm_file::ArmTool;
use tako_protocol::storage::FileError;

use super::acp_registry::ListedAgent;
use super::download::Download;
use super::requests::{self, Requests};
use crate::yaml;

pub const BYTES_IN_A_MEGABYTE: u64 = 1_000_000;
pub const DEFAULT_VERSION_ARGS: [&str; 1] = ["--version"];

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub shown_name: String,
    pub about: Option<About>,
    pub start: Start,
    pub lock: Option<String>,
    pub version_args: Vec<String>,
    pub attach: Option<Attach>,
    pub sign_in: Vec<String>,
    pub mcp_add: Option<String>,
    pub mcp_add_http: Option<String>,
    pub mcp_reconnect: Option<String>,
    pub mcp_config: Vec<McpConfig>,
    pub models: Vec<String>,
    pub efforts: BTreeMap<String, Vec<String>>,
    pub modes: Option<Modes>,
    pub isolate: Option<Delivery>,
    pub search_tools_meta: Map<String, Value>,
    pub requests: Option<Requests>,
    pub deny: Option<Deny>,
    pub sandbox: Option<Sandbox>,
    pub untrusted: Option<Delivery>,
    pub without_mcp: Option<Delivery>,
    pub repo_config: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attach {
    pub command: String,
    pub trusted: Option<String>,
    pub note: Option<String>,
}

impl Attach {
    pub fn program(&self) -> &str {
        self.command.split_whitespace().next().unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    Npm(NpmStart),
    Command(CommandStart),
    Installed(ListedAgent),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub maker: String,
    pub license: String,
    pub page: String,
    pub registry: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakosCopy {
    pub download: Download,
    pub version: String,
    pub megabytes: u64,
    pub runs_with_node: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyFields {
    url: String,
    sha256: String,
    program: PathBuf,
    megabytes: u64,
    #[serde(default)]
    runs_with_node: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpmStart {
    pub adapter: String,
    pub version: String,
    pub sha256: String,
    pub agent_version: Option<AgentVersion>,
    pub own_program: Option<OwnProgram>,
    pub megabytes: Option<AdapterMegabytes>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnProgram {
    pub command: String,
    pub env: String,
    pub oldest_version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterMegabytes {
    pub alone: u64,
    pub with_agent: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentVersion {
    pub package: String,
    pub pointer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandStart {
    pub command: PathBuf,
    pub args: Vec<String>,
    pub version: Option<String>,
    pub sha256: Option<String>,
    pub pty: bool,
    pub takos_copy: Option<TakosCopy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpConfig {
    pub path: String,
    pub format: ConfigFormat,
    pub pointer: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigFormat {
    Json,
    Toml,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modes {
    pub option: String,
    pub read_only: Option<ModeValue>,
    pub ask: Option<ModeValue>,
    pub accept_edits: Option<ModeValue>,
    pub auto_review: Option<ModeValue>,
    pub full_access: Option<ModeValue>,
    #[serde(default)]
    pub env: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModeValue {
    pub value: String,
    #[serde(default)]
    pub refuse_all: bool,
    #[serde(default)]
    pub allow_edits: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    FromRules,
    AllowEdits,
    RefuseAll,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    #[serde(default)]
    pub meta: Map<String, Value>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deny {
    pub pass: DenyPass,
    pub join: Option<String>,
    pub escape: Option<Escape>,
    #[serde(default)]
    pub relative_paths: bool,
    #[serde(default)]
    pub no_globs: bool,
    pub run: Option<String>,
    pub run_any: Option<String>,
    pub edit: Option<String>,
    pub read: Option<String>,
    pub fetch: Option<String>,
    pub mcp: Option<String>,
    pub mcp_server: Option<String>,
    #[serde(default)]
    pub tools: WholeTools,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WholeTools {
    #[serde(default)]
    pub run: Vec<String>,
    #[serde(default)]
    pub edit: Vec<String>,
    #[serde(default)]
    pub read: Vec<String>,
    #[serde(default)]
    pub fetch: Vec<String>,
}

impl WholeTools {
    pub fn hidden(&self) -> Vec<ArmTool> {
        [
            (ArmTool::Read, &self.read),
            (ArmTool::Edit, &self.edit),
            (ArmTool::Run, &self.run),
            (ArmTool::Fetch, &self.fetch),
        ]
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(tool, _)| tool)
        .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DenyPass {
    Meta(String),
    Arg(String),
    Env(BTreeMap<String, String>),
    File(DenyFile),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DenyFile {
    pub text: String,
    pub arg: String,
    #[serde(default = "default_deny_file")]
    pub name: String,
    #[serde(default)]
    pub always: bool,
}

fn default_deny_file() -> String {
    "deny".to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Escape {
    Json,
    Toml,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sandbox {
    pub on: Option<Delivery>,
    pub off: Option<Delivery>,
    #[serde(default)]
    pub bot: BotNeeds,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotNeeds {
    #[serde(default)]
    pub writes: Vec<String>,
    #[serde(default)]
    pub network: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub use_own: bool,
    #[serde(default)]
    pub protect: Protect,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protect {
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub except: Vec<String>,
    #[serde(default)]
    pub watch: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub scripts: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    name: String,
    shown_name: Option<String>,
    about: Option<About>,
    start: StartFields,
    lock: Option<String>,
    version_args: Option<Vec<String>>,
    attach: Option<String>,
    attach_trusted: Option<String>,
    attach_note: Option<String>,
    #[serde(default)]
    sign_in: Vec<String>,
    mcp_add: Option<String>,
    mcp_add_http: Option<String>,
    mcp_reconnect: Option<String>,
    #[serde(default)]
    mcp_config: Vec<McpConfig>,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    efforts: BTreeMap<String, Vec<String>>,
    modes: Option<Modes>,
    isolate: Option<Delivery>,
    #[serde(default)]
    search_tools_meta: Map<String, Value>,
    requests: Option<Requests>,
    deny: Option<Deny>,
    sandbox: Option<Sandbox>,
    untrusted: Option<Delivery>,
    without_mcp: Option<Delivery>,
    #[serde(default)]
    repo_config: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StartFields {
    adapter: Option<String>,
    command: Option<PathBuf>,
    #[serde(default)]
    args: Vec<String>,
    version: Option<String>,
    sha256: Option<String>,
    agent_version: Option<AgentVersion>,
    own_program: Option<OwnProgram>,
    megabytes: Option<AdapterMegabytes>,
    takos_copy: Option<CopyFields>,
    #[serde(default)]
    pty: bool,
}

impl ModeValue {
    pub fn answers(&self) -> Answers {
        if self.refuse_all {
            Answers::RefuseAll
        } else if self.allow_edits {
            Answers::AllowEdits
        } else {
            Answers::FromRules
        }
    }
}

impl Modes {
    pub fn offered(&self) -> Vec<PermissionMode> {
        [
            (PermissionMode::ReadOnly, &self.read_only),
            (PermissionMode::Ask, &self.ask),
            (PermissionMode::AcceptEdits, &self.accept_edits),
            (PermissionMode::AutoReview, &self.auto_review),
            (PermissionMode::FullAccess, &self.full_access),
        ]
        .into_iter()
        .filter(|(_, row)| row.is_some())
        .map(|(mode, _)| mode)
        .collect()
    }

    pub fn check(&self) -> Result<(), String> {
        let sends_both = |mode: &PermissionMode| {
            self.value(*mode)
                .is_some_and(|row| row.refuse_all && row.allow_edits)
        };
        match self.offered().iter().find(|mode| sends_both(mode)) {
            Some(mode) => Err(format!(
                "modes has refuse_all and allow_edits for {}. Keep one.",
                mode.name()
            )),
            None => Ok(()),
        }
    }

    pub fn value(&self, mode: PermissionMode) -> Option<&ModeValue> {
        match mode {
            PermissionMode::ReadOnly => self.read_only.as_ref(),
            PermissionMode::Ask => self.ask.as_ref(),
            PermissionMode::AcceptEdits => self.accept_edits.as_ref(),
            PermissionMode::AutoReview => self.auto_review.as_ref(),
            PermissionMode::FullAccess => self.full_access.as_ref(),
        }
    }
}

impl Start {
    pub fn copy_bytes(&self) -> Option<u64> {
        let megabytes = match self {
            Start::Npm(npm) => npm.megabytes.map(|sizes| sizes.with_agent),
            Start::Command(command) => command.takos_copy.as_ref().map(|copy| copy.megabytes),
            Start::Installed(_) => None,
        };
        megabytes.map(|megabytes| megabytes * BYTES_IN_A_MEGABYTE)
    }
}

impl Profile {
    pub fn installed(agent: ListedAgent) -> Profile {
        Profile {
            name: agent.name.clone(),
            shown_name: agent.shown_name.clone(),
            about: None,
            start: Start::Installed(agent),
            lock: None,
            version_args: Vec::new(),
            attach: None,
            sign_in: Vec::new(),
            mcp_add: None,
            mcp_add_http: None,
            mcp_reconnect: None,
            mcp_config: Vec::new(),
            models: Vec::new(),
            efforts: BTreeMap::new(),
            modes: None,
            isolate: None,
            search_tools_meta: Map::new(),
            requests: None,
            deny: None,
            sandbox: None,
            untrusted: None,
            without_mcp: None,
            repo_config: Vec::new(),
        }
    }

    pub fn offered_modes(&self) -> Vec<PermissionMode> {
        self.modes.as_ref().map(Modes::offered).unwrap_or_default()
    }
}

pub fn parse(path: &Path, text: &str) -> Result<Profile, FileError> {
    let file: ProfileFile = yaml::parse(path, text)?;
    let start = start_form(file.start).map_err(|message| yaml::file_error(path, message))?;
    check_name(&file.name).map_err(|message| yaml::file_error(path, message))?;
    check_shown_name(file.shown_name.as_deref())
        .map_err(|message| yaml::file_error(path, message))?;
    if let Some(requests) = &file.requests {
        requests::check(requests).map_err(|message| yaml::file_error(path, message))?;
    }
    if let Some(modes) = &file.modes {
        modes
            .check()
            .map_err(|message| yaml::file_error(path, message))?;
    }
    check_repo_config(&file.repo_config).map_err(|message| yaml::file_error(path, message))?;
    check_efforts(&file.models, &file.efforts)
        .map_err(|message| yaml::file_error(path, message))?;
    let attach = attach_fields(file.attach, file.attach_trusted, file.attach_note)
        .map_err(|message| yaml::file_error(path, message))?;
    if let Some(sandbox) = &file.sandbox {
        check_protect(&sandbox.bot.protect).map_err(|message| yaml::file_error(path, message))?;
    }
    Ok(Profile {
        shown_name: file.shown_name.unwrap_or_else(|| file.name.clone()),
        name: file.name,
        about: file.about,
        start,
        lock: file.lock,
        version_args: file
            .version_args
            .unwrap_or_else(|| DEFAULT_VERSION_ARGS.map(String::from).to_vec()),
        attach,
        sign_in: file.sign_in,
        mcp_add: file.mcp_add,
        mcp_add_http: file.mcp_add_http,
        mcp_reconnect: file.mcp_reconnect,
        mcp_config: file.mcp_config,
        models: file.models,
        efforts: file.efforts,
        modes: file.modes,
        isolate: file.isolate,
        search_tools_meta: file.search_tools_meta,
        requests: file.requests,
        deny: file.deny,
        sandbox: file.sandbox,
        untrusted: file.untrusted,
        without_mcp: file.without_mcp,
        repo_config: file.repo_config,
    })
}

fn check_shown_name(shown_name: Option<&str>) -> Result<(), String> {
    if shown_name.is_some_and(|name| name.trim().is_empty()) {
        Err("shown_name is empty. Write a name, or remove the field.".to_string())
    } else {
        Ok(())
    }
}

fn attach_fields(
    command: Option<String>,
    trusted: Option<String>,
    note: Option<String>,
) -> Result<Option<Attach>, String> {
    match command {
        Some(command) => Ok(Some(Attach {
            command,
            trusted,
            note,
        })),
        None if trusted.is_some() || note.is_some() => {
            Err("attach_trusted and attach_note need an attach command.".to_string())
        }
        None => Ok(None),
    }
}

fn check_efforts(models: &[String], efforts: &BTreeMap<String, Vec<String>>) -> Result<(), String> {
    for (model, listed) in efforts {
        if !models.contains(model) {
            return Err(format!(
                "efforts lists {model:?}, but models doesn't. Add it to models, or remove its efforts."
            ));
        }
        if listed.iter().any(|effort| effort.trim().is_empty()) {
            return Err(format!("efforts for {model:?} holds an empty effort."));
        }
        if let Some(repeated) = first_repeat(listed) {
            return Err(format!("efforts for {model:?} lists {repeated:?} twice."));
        }
    }
    Ok(())
}

fn first_repeat(listed: &[String]) -> Option<&String> {
    listed
        .iter()
        .enumerate()
        .find(|(index, effort)| listed[..*index].contains(effort))
        .map(|(_, effort)| effort)
}

fn check_repo_config(paths: &[String]) -> Result<(), String> {
    match paths.iter().find(|path| !is_repo_path(path)) {
        Some(path) => Err(format!(
            "repo_config takes paths inside the repo, like .claude/settings.json, but one is {path:?}."
        )),
        None => Ok(()),
    }
}

fn is_repo_path(path: &str) -> bool {
    let components: Vec<Component> = Path::new(path).components().collect();
    !components.is_empty()
        && components
            .iter()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn check_protect(protect: &Protect) -> Result<(), String> {
    check_pointers("watch", &protect.watch)?;
    check_pointers("scripts", &protect.scripts)
}

fn check_pointers(field: &str, files: &BTreeMap<String, Vec<String>>) -> Result<(), String> {
    match files
        .values()
        .flatten()
        .find(|pointer| !pointer.starts_with('/'))
    {
        Some(pointer) => Err(format!(
            "sandbox.bot.protect.{field} holds {pointer:?}. A JSON Pointer starts with /, like /mcpServers."
        )),
        None => Ok(()),
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        Err("name can't be empty.".to_string())
    } else {
        Ok(())
    }
}

fn start_form(fields: StartFields) -> Result<Start, String> {
    match (fields.adapter.clone(), fields.command.clone()) {
        (Some(adapter), None) => npm_start(adapter, fields),
        (None, Some(_)) if fields.agent_version.is_some() => {
            Err("agent_version works only with adapter, not with command.".to_string())
        }
        (None, Some(_)) if fields.own_program.is_some() || fields.megabytes.is_some() => {
            Err("own_program and megabytes work only with adapter, not with command.".to_string())
        }
        (None, Some(command)) => {
            let takos_copy = fields
                .takos_copy
                .map(|copy| takos_copy(copy, fields.version.as_deref()))
                .transpose()?;
            Ok(Start::Command(CommandStart {
                command,
                args: fields.args,
                version: fields.version,
                sha256: fields.sha256.map(checked_sha256).transpose()?,
                pty: fields.pty,
                takos_copy,
            }))
        }
        (Some(_), Some(_)) => Err("start has both adapter and command. Keep one.".to_string()),
        (None, None) => Err("start needs adapter or command.".to_string()),
    }
}

fn takos_copy(fields: CopyFields, version: Option<&str>) -> Result<TakosCopy, String> {
    let version = version.ok_or("takos_copy needs version: the one tako tested.")?;
    check_version(version)?;
    let download = Download {
        url: fields.url,
        sha256: checked_sha256(fields.sha256)?,
        program: fields.program,
    };
    if !download.is_safe() {
        return Err(
            "takos_copy needs an https url, and a program inside the download.".to_string(),
        );
    }
    Ok(TakosCopy {
        download,
        version: version.to_string(),
        megabytes: fields.megabytes,
        runs_with_node: fields.runs_with_node,
    })
}

fn npm_start(adapter: String, fields: StartFields) -> Result<Start, String> {
    if !fields.args.is_empty() || fields.pty || fields.takos_copy.is_some() {
        return Err(
            "args, pty, and takos_copy work only with command, not with adapter.".to_string(),
        );
    }
    let version = fields
        .version
        .ok_or("An adapter needs version, like 0.118.1.")?;
    let sha256 = fields
        .sha256
        .ok_or("An adapter needs sha256: its npm tarball's checksum.")?;
    check_package(&adapter)?;
    check_version(&version)?;
    if let Some(agent_version) = &fields.agent_version {
        check_agent_version(agent_version)?;
    }
    if let Some(own_program) = &fields.own_program {
        check_own_program(own_program)?;
    }
    Ok(Start::Npm(NpmStart {
        adapter,
        version,
        sha256: checked_sha256(sha256)?,
        agent_version: fields.agent_version,
        own_program: fields.own_program,
        megabytes: fields.megabytes,
    }))
}

fn check_own_program(own: &OwnProgram) -> Result<(), String> {
    let is_a_name = !own.command.trim().is_empty() && !own.command.contains('/');
    if !is_a_name {
        return Err(format!(
            "own_program.command must be a program's name, like claude, but it's {:?}.",
            own.command
        ));
    }
    if own.env.trim().is_empty() || own.env.contains('=') {
        return Err(format!(
            "own_program.env must be a variable's name, like CODEX_PATH, but it's {:?}.",
            own.env
        ));
    }
    own.oldest_version.as_deref().map_or(Ok(()), check_version)
}

fn check_agent_version(agent_version: &AgentVersion) -> Result<(), String> {
    check_package(&agent_version.package)?;
    if agent_version.pointer.starts_with('/') {
        Ok(())
    } else {
        Err(format!(
            "agent_version holds the pointer {:?}. A JSON Pointer starts with /, like /version.",
            agent_version.pointer
        ))
    }
}

fn checked_sha256(sha256: String) -> Result<String, String> {
    let is_hex = sha256.len() == 64 && sha256.chars().all(|digit| digit.is_ascii_hexdigit());
    if is_hex {
        Ok(sha256.to_ascii_lowercase())
    } else {
        Err(format!(
            "sha256 must be 64 hex digits, but it's {sha256:?}."
        ))
    }
}

fn check_package(package: &str) -> Result<(), String> {
    let bare = match package.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .and_then(|(scope, name)| is_package_part(scope).then_some(name)),
        None => Some(package),
    };
    if bare.is_some_and(is_package_part) {
        Ok(())
    } else {
        Err(format!(
            "{package:?} isn't an npm package name, like @scope/name."
        ))
    }
}

fn is_package_part(part: &str) -> bool {
    let allowed = |character: char| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '-' | '.' | '_' | '~')
    };
    !part.is_empty() && !part.starts_with('.') && part.chars().all(allowed)
}

fn check_version(version: &str) -> Result<(), String> {
    let (core, _) = version.split_once(['-', '+']).unwrap_or((version, ""));
    let parts: Vec<&str> = core.split('.').collect();
    let is_exact = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|digit| digit.is_ascii_digit()));
    let allowed =
        |character: char| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+');
    if is_exact && version.chars().all(allowed) {
        Ok(())
    } else {
        Err(format!(
            "version must be an exact version, like 0.118.1, but it's {version:?}."
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SHA: &str = "a10882f537929c6dd27214d4a6791ef3c5a7b663c3f4e1ac8c072780c44332f9";

    fn parsed(text: &str) -> Profile {
        parse(Path::new("agents/test.yaml"), text).unwrap()
    }

    fn error(text: &str) -> FileError {
        parse(Path::new("agents/test.yaml"), text).unwrap_err()
    }

    fn npm_profile() -> String {
        format!(
            "name: claude-code\nstart:\n    adapter: \"@agentclientprotocol/claude-agent-acp\"\n    version: 0.118.1\n    sha256: {SHA}\n"
        )
    }

    #[test]
    fn reads_the_npm_form() {
        let profile = parsed(&npm_profile());
        assert_eq!(
            profile.start,
            Start::Npm(NpmStart {
                adapter: "@agentclientprotocol/claude-agent-acp".to_string(),
                version: "0.118.1".to_string(),
                sha256: SHA.to_string(),
                agent_version: None,
                own_program: None,
                megabytes: None,
            })
        );
    }

    #[test]
    fn reads_which_program_of_yours_an_adapter_can_run() {
        let own = |value: &str| format!("{}    own_program: {value}\n", npm_profile());
        let sizes = "    megabytes: { alone: 56, with_agent: 381 }\n";
        let text = own("{ command: acme, env: ACME_PATH, oldest_version: 2.1.327 }") + sizes;
        let Start::Npm(npm) = parsed(&text).start else {
            panic!("not the npm form");
        };
        assert_eq!(
            npm.own_program,
            Some(OwnProgram {
                command: "acme".to_string(),
                env: "ACME_PATH".to_string(),
                oldest_version: Some("2.1.327".to_string()),
            })
        );
        assert_eq!(
            npm.megabytes,
            Some(AdapterMegabytes {
                alone: 56,
                with_agent: 381,
            })
        );
        for (bad, reason) in [
            ("{ command: /bin/acme, env: ACME_PATH }", "a program's name"),
            ("{ command: acme, env: A=B }", "a variable's name"),
            (
                "{ command: acme, env: ACME_PATH, oldest_version: '2' }",
                "an exact version",
            ),
        ] {
            let message = error(&own(bad)).message;
            assert!(message.contains(reason), "{message}");
        }
    }

    #[test]
    fn a_command_takes_no_own_program() {
        let text = "name: a\nstart:\n    command: a\n    own_program: { command: b, env: B }\n";
        assert!(error(text).message.contains("work only with adapter"));
    }

    #[test]
    fn reads_where_the_agents_own_version_is() {
        let field = |value: &str| format!("{}    agent_version: {value}\n", npm_profile());
        let profile = parsed(&field("{ package: \"@acme/agent\", pointer: /version }"));
        let Start::Npm(npm) = profile.start else {
            panic!("not the npm form");
        };
        assert_eq!(
            npm.agent_version,
            Some(AgentVersion {
                package: "@acme/agent".to_string(),
                pointer: "/version".to_string(),
            })
        );
        for (bad, reason) in [
            ("{ package: ../agent, pointer: /version }", "npm package"),
            ("{ package: agent, pointer: version }", "JSON Pointer"),
        ] {
            assert!(error(&field(bad)).message.contains(reason), "{bad}");
        }
    }

    #[test]
    fn a_command_takes_no_agent_version() {
        let text = "name: a\nstart:\n    command: a\n    agent_version: { package: a, pointer: /version }\n";
        assert!(error(text).message.contains("only with adapter"));
    }

    #[test]
    fn reads_the_command_form() {
        let profile = parsed(
            "name: gemini\nstart:\n    command: gemini\n    args: [\"--acp\"]\n    version: 0.74.1\n",
        );
        assert_eq!(
            profile.start,
            Start::Command(CommandStart {
                command: PathBuf::from("gemini"),
                args: vec!["--acp".to_string()],
                version: Some("0.74.1".to_string()),
                sha256: None,
                pty: false,
                takos_copy: None,
            })
        );
    }

    #[test]
    fn version_args_default_to_version() {
        let profile = parsed("name: gemini\nstart:\n    command: gemini\n");
        assert_eq!(profile.version_args, ["--version"]);
    }

    #[test]
    fn reads_version_args() {
        let profile =
            parsed("name: kiro\nstart:\n    command: kiro-cli\nversion_args: [version]\n");
        assert_eq!(profile.version_args, ["version"]);
    }

    #[test]
    fn reads_modes_and_refuse_all() {
        let text = "name: codex\nstart:\n    command: codex-acp\nmodes:\n    option: mode\n    read_only: { value: read-only, refuse_all: true }\n    ask: { value: read-only }\n";
        let profile = parsed(text);
        let modes = profile.modes.as_ref().unwrap();
        assert_eq!(modes.option, "mode");
        assert!(modes.value(PermissionMode::ReadOnly).unwrap().refuse_all);
        assert!(!modes.value(PermissionMode::Ask).unwrap().refuse_all);
        assert_eq!(
            profile.offered_modes(),
            [PermissionMode::ReadOnly, PermissionMode::Ask]
        );
    }

    #[test]
    fn reads_the_shown_name() {
        let text = "name: claude-code\nshown_name: Claude Code\nstart:\n    command: a\n";
        assert_eq!(parsed(text).shown_name, "Claude Code");
    }

    #[test]
    fn a_profile_with_no_shown_name_shows_its_id() {
        let text = "name: mine\nstart:\n    command: a\n";
        assert_eq!(parsed(text).shown_name, "mine");
    }

    #[test]
    fn an_empty_shown_name_is_an_error() {
        let text = "name: mine\nshown_name: \" \"\nstart:\n    command: a\n";
        assert!(error(text).message.contains("shown_name is empty"));
    }

    #[test]
    fn a_mode_says_who_answers_its_requests() {
        let modes = |row: &str| {
            format!(
                "name: a\nstart:\n    command: a\nmodes:\n    option: mode\n    accept_edits: {row}\n"
            )
        };
        let answers = |row: &str| {
            let profile = parsed(&modes(row));
            let mode = profile.modes.unwrap().accept_edits.unwrap();
            mode.answers()
        };
        assert_eq!(answers("{ value: a }"), Answers::FromRules);
        assert_eq!(
            answers("{ value: a, allow_edits: true }"),
            Answers::AllowEdits
        );
        assert_eq!(
            answers("{ value: a, refuse_all: true }"),
            Answers::RefuseAll
        );
        let both = modes("{ value: a, refuse_all: true, allow_edits: true }");
        assert!(error(&both).message.contains("for Accept edits. Keep one."));
    }

    #[test]
    fn a_profile_with_no_modes_offers_none() {
        assert!(parsed(&npm_profile()).offered_modes().is_empty());
    }

    #[test]
    fn reads_every_deny_pass_form() {
        let passes = [
            (
                "meta: claudeCode.options.disallowedTools",
                DenyPass::Meta("claudeCode.options.disallowedTools".to_string()),
            ),
            (
                "arg: \"--deny-tool={rule}\"",
                DenyPass::Arg("--deny-tool={rule}".to_string()),
            ),
            (
                "env: { OPENCODE_CONFIG_CONTENT: \"{rules}\" }",
                DenyPass::Env(BTreeMap::from([(
                    "OPENCODE_CONFIG_CONTENT".to_string(),
                    "{rules}".to_string(),
                )])),
            ),
            (
                "file: { text: \"{rules}\", arg: \"--policy={file}\" }",
                DenyPass::File(DenyFile {
                    text: "{rules}".to_string(),
                    arg: "--policy={file}".to_string(),
                    name: "deny".to_string(),
                    always: false,
                }),
            ),
        ];
        for (yaml, expected) in passes {
            let text = format!(
                "name: a\nstart:\n    command: a\ndeny:\n    pass:\n        {yaml}\n    run: \"x({{cmd}})\"\n"
            );
            assert_eq!(parsed(&text).deny.unwrap().pass, expected, "{yaml}");
        }
    }

    #[test]
    fn reads_isolate_and_sandbox() {
        let text = "name: a\nstart:\n    command: a\nisolate:\n    meta:\n        claudeCode.options.settingSources: []\nsandbox:\n    on:\n        env: { GROK_SANDBOX: workspace }\n    bot:\n        writes: [~/.codex]\n        use_own: true\n";
        let profile = parsed(text);
        assert_eq!(
            profile.isolate.unwrap().meta["claudeCode.options.settingSources"],
            json!([])
        );
        let sandbox = profile.sandbox.unwrap();
        assert_eq!(sandbox.on.unwrap().env["GROK_SANDBOX"], "workspace");
        assert!(sandbox.bot.use_own);
        assert_eq!(sandbox.bot.writes, ["~/.codex"]);
    }

    #[test]
    fn reads_protect() {
        let text = "name: a\nstart:\n    command: a\nsandbox:\n    bot:\n        protect:\n            paths: [~/.a/hooks]\n            except: [\"~/.a/projects/{worktree_dashed}\"]\n            watch:\n                ~/.a.json: [/mcpServers]\n";
        let protect = parsed(text).sandbox.unwrap().bot.protect;
        assert_eq!(protect.paths, ["~/.a/hooks"]);
        assert_eq!(protect.except, ["~/.a/projects/{worktree_dashed}"]);
        assert_eq!(protect.watch["~/.a.json"], ["/mcpServers"]);
    }

    #[test]
    fn a_bad_watch_pointer_is_an_error() {
        let text = "name: a\nstart:\n    command: a\nsandbox:\n    bot:\n        protect:\n            watch:\n                ~/.a.json: [mcpServers]\n";
        assert!(error(text).message.contains("JSON Pointer"));
    }

    #[test]
    fn reads_script_pointers() {
        let text = "name: a\nstart:\n    command: a\nsandbox:\n    bot:\n        protect:\n            scripts:\n                ~/.a/settings.json: [/statusLine/command, \"/hooks/*/*/command\"]\n";
        let protect = parsed(text).sandbox.unwrap().bot.protect;
        assert_eq!(
            protect.scripts["~/.a/settings.json"],
            ["/statusLine/command", "/hooks/*/*/command"]
        );
    }

    #[test]
    fn a_bad_script_pointer_is_an_error() {
        let text = "name: a\nstart:\n    command: a\nsandbox:\n    bot:\n        protect:\n            scripts:\n                ~/.a/settings.json: [statusLine]\n";
        assert!(error(text).message.contains("protect.scripts"));
    }

    #[test]
    fn an_unknown_protect_field_is_an_error() {
        let text = "name: a\nstart:\n    command: a\nsandbox:\n    bot:\n        protect:\n            path: [x]\n";
        assert!(parse(Path::new("agents/test.yaml"), text).is_err());
    }

    #[test]
    fn reads_the_attach_fields() {
        let text = "name: codex\nstart:\n    command: codex-acp\nattach: codex resume {session}\nattach_trusted: -c projects={{quoted_worktree}={trust_level=\"trusted\"}}\nattach_note: Pick Yes.\n";
        assert_eq!(
            parsed(text).attach,
            Some(Attach {
                command: "codex resume {session}".to_string(),
                trusted: Some(
                    "-c projects={{quoted_worktree}={trust_level=\"trusted\"}}".to_string()
                ),
                note: Some("Pick Yes.".to_string()),
            })
        );
    }

    #[test]
    fn an_attach_note_without_attach_is_an_error() {
        let text = "name: codex\nstart:\n    command: codex-acp\nattach_note: Pick Yes.\n";
        assert!(error(text).message.contains("need an attach command"));
    }

    #[test]
    fn reads_untrusted() {
        let text = "name: kiro\nstart:\n    command: kiro-cli\nuntrusted:\n    args: [\"--workspace-trust=untrusted\"]\n";
        assert_eq!(
            parsed(text).untrusted.unwrap().args,
            ["--workspace-trust=untrusted"]
        );
    }

    #[test]
    fn reads_an_untrusted_env_value_written_as_a_map() {
        let text = "name: codex\nstart:\n    command: codex-acp\nuntrusted:\n    env:\n        CODEX_CONFIG:\n            projects:\n                \"{folder}\": { trust_level: untrusted }\n";
        assert_eq!(
            parsed(text).untrusted.unwrap().env["CODEX_CONFIG"],
            json!({ "projects": { "{folder}": { "trust_level": "untrusted" } } })
        );
    }

    #[test]
    fn reads_repo_config() {
        let text = "name: a\nstart:\n    command: a\nrepo_config: [.claude/settings.json, .claude/agents]\n";
        assert_eq!(
            parsed(text).repo_config,
            [".claude/settings.json", ".claude/agents"]
        );
    }

    #[test]
    fn repo_config_defaults_to_none() {
        assert!(parsed(&npm_profile()).repo_config.is_empty());
    }

    #[test]
    fn a_repo_config_path_must_stay_in_the_repo() {
        for path in ["/etc/hosts", "../x", ".claude/../../x", "", "./"] {
            let text = format!("name: a\nstart:\n    command: a\nrepo_config: [{path:?}]\n");
            assert!(error(&text).message.contains("inside the repo"), "{path}");
        }
    }

    #[test]
    fn reads_requests() {
        let text = "name: a\nstart:\n    command: a\nrequests:\n    command: [/rawInput/command]\n    mcp:\n        server: /rawInput/server\n        tool: /rawInput/tool\n";
        let requests = parsed(text).requests.unwrap();
        assert_eq!(requests.command, ["/rawInput/command"]);
        assert_eq!(
            requests.mcp.unwrap().tool.as_deref(),
            Some("/rawInput/tool")
        );
    }

    #[test]
    fn reads_mcp_add_http_and_mcp_config() {
        let text = "name: codex\nstart:\n    command: codex\nmcp_add_http: codex mcp add {name} --url {url}\nmcp_config:\n    - { path: ~/.codex/config.toml, format: toml, pointer: /mcp_servers }\n";
        let profile = parsed(text);
        assert_eq!(
            profile.mcp_add_http.as_deref(),
            Some("codex mcp add {name} --url {url}")
        );
        assert_eq!(
            profile.mcp_config,
            [McpConfig {
                path: "~/.codex/config.toml".to_string(),
                format: ConfigFormat::Toml,
                pointer: "/mcp_servers".to_string(),
            }]
        );
    }

    #[test]
    fn a_bad_request_pointer_is_an_error() {
        let text = "name: a\nstart:\n    command: a\nrequests:\n    command: [rawInput]\n";
        assert!(error(text).message.contains("JSON Pointer"));
    }

    #[test]
    fn reads_efforts_per_model() {
        let text = "name: a\nstart:\n    command: a\nmodels: [big, small]\nefforts:\n    big: [low, medium, high]\n    small: []\n";
        let profile = parsed(text);
        assert_eq!(profile.efforts["big"], ["low", "medium", "high"]);
        assert!(profile.efforts["small"].is_empty());
    }

    #[test]
    fn efforts_default_to_none() {
        assert!(parsed(&npm_profile()).efforts.is_empty());
    }

    #[test]
    fn efforts_for_a_model_not_in_models_is_an_error() {
        let text = "name: a\nstart:\n    command: a\nmodels: [big]\nefforts:\n    tiny: [low]\n";
        assert!(error(text).message.contains("models doesn't"));
    }

    #[test]
    fn an_empty_or_repeated_effort_is_an_error() {
        let empty =
            "name: a\nstart:\n    command: a\nmodels: [big]\nefforts:\n    big: [low, \"\"]\n";
        assert!(error(empty).message.contains("empty effort"));
        let repeated =
            "name: a\nstart:\n    command: a\nmodels: [big]\nefforts:\n    big: [low, low]\n";
        assert!(error(repeated).message.contains("twice"));
    }

    #[test]
    fn an_unknown_field_is_an_error_with_a_line() {
        let error = error("name: a\nstart:\n    command: a\nmodels: [x]\nmodle: x\n");
        assert_eq!(error.line, Some(5));
    }

    #[test]
    fn start_needs_one_form() {
        assert!(
            error("name: a\nstart:\n    args: [x]\n")
                .message
                .contains("adapter or command")
        );
        let both = format!("{}    command: a\n", npm_profile());
        assert!(error(&both).message.contains("both"));
    }

    #[test]
    fn an_adapter_needs_a_version_and_a_checksum() {
        let text = "name: a\nstart:\n    adapter: a\n    sha256: x\n";
        assert!(error(text).message.contains("version"));
        let text = "name: a\nstart:\n    adapter: a\n    version: 1.0.0\n";
        assert!(error(text).message.contains("sha256"));
    }

    #[test]
    fn an_adapter_version_must_be_exact() {
        for version in ["^0.178.0", "latest", "1.0", "../1.0.0"] {
            let text = npm_profile().replace("0.118.1", version);
            assert!(error(&text).message.contains("exact"), "{version}");
        }
        let text = npm_profile().replace("0.118.1", "1.0.0-beta.2");
        assert_eq!(
            parsed(&text).start,
            Start::Npm(NpmStart {
                adapter: "@agentclientprotocol/claude-agent-acp".to_string(),
                version: "1.0.0-beta.2".to_string(),
                sha256: SHA.to_string(),
                agent_version: None,
                own_program: None,
                megabytes: None,
            })
        );
    }

    #[test]
    fn an_adapter_must_be_a_package_name() {
        for adapter in ["../evil", "@scope/../x", "@scope", "Big", "a/b"] {
            let text = npm_profile().replace("@agentclientprotocol/claude-agent-acp", adapter);
            assert!(error(&text).message.contains("npm package"), "{adapter}");
        }
    }

    #[test]
    fn a_checksum_must_be_hex() {
        let text = npm_profile().replace(SHA, "abc");
        assert!(error(&text).message.contains("64 hex"));
    }

    #[test]
    fn a_name_cant_be_empty() {
        let text = npm_profile().replace("claude-code", "\"\"");
        assert!(error(&text).message.contains("empty"));
    }
}
