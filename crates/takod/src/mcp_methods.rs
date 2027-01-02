use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value};
use tako_platform::secrets::SecretStore;
use tako_protocol::bot::BotId;
use tako_protocol::mcp_server::{
    McpScope, McpServerList, McpServerSignInResult, NameTakenData, SignInAnswer, SignInId,
    secret_name,
};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::types::{Empty, InvalidParamsData, SessionId};
use tako_protocol::{RpcError, code};

use crate::bots::{found as bot_found, servers};
use crate::daemon::Daemon;
use crate::mcp::edit::{self, EditError};
use crate::mcp::found::{self, FoundEntry};
use crate::mcp::list::{self, Entry, Source};
pub use crate::mcp::reconnect::reconnect;
use crate::mcp::{agent_add, yours};
use crate::params::field;
use crate::rules::repo;
use crate::rules::write::RepoEdit;
use crate::secrets::fill::{CLOSING, FillError, OPENING};
use crate::trust::files::MCP_FILE as REPO_FILE;
use crate::trust_methods;

const SECRET_FIELDS: [&str; 2] = ["env", "headers"];

struct Planned {
    edit: RepoEdit,
    secrets: Vec<String>,
}

impl Planned {
    fn without_secrets(edit: RepoEdit) -> Planned {
        Planned {
            edit,
            secrets: Vec::new(),
        }
    }
}

struct Place {
    file: PathBuf,
    folder: Option<SessionFolder>,
}

struct SessionFolder {
    path: PathBuf,
    own: RepoOrFolder,
}

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<McpServerList, RpcError> {
    let session: Option<SessionId> = field(params.as_ref(), "session")?;
    let bot: Option<BotId> = field(params.as_ref(), "bot")?;
    if let Some(session) = &session {
        daemon.session_folders(session)?;
    }
    let sources = match &bot {
        Some(bot) => servers::sources_of(&daemon, &bot_found::one(&daemon, bot).await?),
        None => yours::sources(&daemon, session.as_ref()),
    };
    Ok(yours::server_list(&daemon, sources).await)
}

pub async fn report_sign_in(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let server: String = field(params.as_ref(), "server")?;
    let agent: String = field(params.as_ref(), "agent")?;
    if daemon.mcp().sign_in_needed().mark(&server, &agent) {
        yours::notify_changed(&daemon).await;
    }
    Ok(Empty {})
}

pub async fn sign_in(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<McpServerSignInResult, RpcError> {
    let sign_in: SignInId = field(params.as_ref(), "sign_in")?;
    let answer: SignInAnswer = field(params.as_ref(), "answer")?;
    let url = daemon.mcp().sign_ins().answer(&sign_in, answer)?;
    yours::notify_changed(&daemon).await;
    Ok(McpServerSignInResult { url })
}

pub async fn add(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = params.as_ref();
    let name = server_name(params)?;
    let server: Value = field(params, "server")?;
    let entry = list::parse_entry(&server).map_err(|reason| invalid("server", reason))?;
    let place = place(&daemon, params)?;
    if let Some(folder) = &place.folder
        && !entry.secret_names().is_empty()
    {
        let refused = FillError::RepoFile(folder.own);
        return Err(invalid("server", refused.to_string()));
    }
    write(&daemon, place, move |file| {
        edit::add(file, &name, server)
            .map(Planned::without_secrets)
            .map_err(|error| edit_error(error, &name, file))
    })
    .await
}

pub async fn remove(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = params.as_ref();
    let name: String = field(params, "name")?;
    let place = place(&daemon, params)?;
    write(&daemon, place, move |file| {
        edit::remove(file, &name)
            .map(Planned::without_secrets)
            .map_err(|error| edit_error(error, &name, file))
    })
    .await
}

pub async fn copy(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let agent: String = field(params.as_ref(), "agent")?;
    let name = server_name(params.as_ref())?;
    let profile = yours::usable_profiles(&daemon)
        .into_iter()
        .find(|profile| profile.name == agent)
        .ok_or_else(|| RpcError::not_found("agent", &agent))?;
    let user_home = daemon.config().agent_env.user_home.clone();
    let store = Arc::clone(&daemon.config().secrets);
    let place = Place {
        file: yours::global_file(&daemon.config().home),
        folder: None,
    };
    write(&daemon, place, move |file| {
        let found = found::read(&agent, &profile.mcp_config, user_home.as_deref())
            .into_iter()
            .find(|found| found.name == name)
            .ok_or_else(|| RpcError::not_found("MCP server", &name))?;
        copy_into(file, &found, store.as_ref())
    })
    .await
}

pub async fn add_to_agent(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let name: String = field(params.as_ref(), "name")?;
    let agent: String = field(params.as_ref(), "agent")?;
    let profile = yours::usable_profiles(&daemon)
        .into_iter()
        .find(|profile| profile.name == agent)
        .ok_or_else(|| RpcError::not_found("agent", &agent))?;
    let entry = global_entry(&daemon, &name, &agent).await?;
    let line = agent_add::command_line(&profile, &name, &entry)
        .map_err(|reason| RpcError::cant_add(&agent, &reason))?;
    let env = daemon.agents().env().await;
    agent_add::run(&line, &env, &daemon.secret_values())
        .await
        .map_err(|reason| RpcError::cant_add(&agent, &reason))?;
    Ok(Empty {})
}

async fn global_entry(daemon: &Daemon, name: &str, agent: &str) -> Result<Entry, RpcError> {
    let sources = vec![Source::global(&daemon.config().home)];
    let servers = tokio::task::spawn_blocking(move || list::read_all(&sources).servers)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    let server = servers
        .into_iter()
        .find(|server| server.name == name)
        .ok_or_else(|| RpcError::not_found("MCP server", name))?;
    server
        .entry
        .map_err(|reason| RpcError::cant_add(agent, &reason))
}

fn server_name(params: Option<&Value>) -> Result<String, RpcError> {
    let name: String = field(params, "name")?;
    list::check_name(&name).map_err(|reason| invalid("name", reason))?;
    Ok(name)
}

fn invalid(field: &str, message: String) -> RpcError {
    RpcError::new(code::INVALID_PARAMS, message).with_data(InvalidParamsData {
        field: field.to_string(),
    })
}

fn place(daemon: &Daemon, params: Option<&Value>) -> Result<Place, RpcError> {
    let scope: McpScope = field(params, "scope")?;
    match scope {
        McpScope::Global => Ok(Place {
            file: yours::global_file(&daemon.config().home),
            folder: None,
        }),
        McpScope::Repo => {
            let folder: PathBuf = field(params, "folder")?;
            check_session_folder(daemon, &folder)?;
            Ok(Place {
                file: folder.join(REPO_FILE),
                folder: Some(SessionFolder {
                    own: daemon.trust().repo_or_folder(&folder),
                    path: folder,
                }),
            })
        }
    }
}

fn check_session_folder(daemon: &Daemon, folder: &Path) -> Result<(), RpcError> {
    let is_open = daemon
        .list_sessions()
        .sessions
        .iter()
        .any(|session| session.folders.iter().any(|open| open == folder));
    if is_open {
        Ok(())
    } else {
        Err(RpcError::not_found(
            "session folder",
            &folder.display().to_string(),
        ))
    }
}

async fn write(
    daemon: &Arc<Daemon>,
    place: Place,
    plan: impl FnOnce(&Path) -> Result<Planned, RpcError> + Send + 'static,
) -> Result<Empty, RpcError> {
    let writing = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || apply(&writing, &place, plan))
        .await
        .map_err(|error| RpcError::internal(error.to_string()))??;
    yours::notify_changed(daemon).await;
    Ok(Empty {})
}

fn apply(
    daemon: &Daemon,
    place: &Place,
    plan: impl FnOnce(&Path) -> Result<Planned, RpcError>,
) -> Result<(), RpcError> {
    if let Some(folder) = &place.folder {
        list::refuse_a_link_out_of_the_repo(&folder.path, folder.own, &place.file)
            .map_err(RpcError::mcp_file_broken)?;
    }
    let planned = plan(&place.file)?;
    let saved = record_and_save(daemon, place, &planned.edit);
    if saved.is_err() {
        delete_secrets(daemon.config().secrets.as_ref(), &planned.secrets);
    }
    saved
}

fn record_and_save(daemon: &Daemon, place: &Place, edit: &RepoEdit) -> Result<(), RpcError> {
    if let Some(folder) = &place.folder {
        match repo::record_own_file(daemon, &folder.path, REPO_FILE, edit) {
            Ok(true) => {}
            Ok(false) => return Err(RpcError::not_trusted(&folder.path, folder.own)),
            Err(error) => {
                return Err(RpcError::internal(format!(
                    "Can't write the trust record: {error}"
                )));
            }
        }
    }
    edit::save(&place.file, &edit.after).map_err(|error| {
        RpcError::internal(format!("Can't write {}: {error}", place.file.display()))
    })?;
    if let Some(folder) = &place.folder {
        trust_methods::check_now(daemon, &folder.path);
    }
    Ok(())
}

fn delete_secrets(store: &dyn SecretStore, names: &[String]) {
    for name in names {
        let _ = store.delete(name);
    }
}

fn edit_error(error: EditError, name: &str, file: &Path) -> RpcError {
    match error {
        EditError::Broken(error) => RpcError::mcp_file_broken(error),
        EditError::Taken => RpcError::name_taken(name, file),
        EditError::Missing => RpcError::not_found("MCP server", name),
        EditError::Write(message) => {
            RpcError::internal(format!("Can't write {}: {message}", file.display()))
        }
    }
}

fn copy_into(
    file: &Path,
    found: &FoundEntry,
    store: &dyn SecretStore,
) -> Result<Planned, RpcError> {
    let (entry, secrets) = move_secrets(file, &found.name, &found.entry, store)?;
    match edit::add(file, &found.name, entry) {
        Ok(edit) => Ok(Planned { edit, secrets }),
        Err(error) => {
            delete_secrets(store, &secrets);
            Err(edit_error(error, &found.name, file))
        }
    }
}

fn move_secrets(
    file: &Path,
    server: &str,
    entry: &Value,
    store: &dyn SecretStore,
) -> Result<(Value, Vec<String>), RpcError> {
    let mut entry = entry.clone();
    let mut saved = Vec::new();
    for field in SECRET_FIELDS {
        let Some(Value::Object(values)) = entry.get_mut(field) else {
            continue;
        };
        if let Err(error) = move_each(file, server, values, store, &mut saved) {
            delete_secrets(store, &saved);
            return Err(error);
        }
    }
    Ok((entry, saved))
}

fn move_each(
    file: &Path,
    server: &str,
    values: &mut Map<String, Value>,
    store: &dyn SecretStore,
    saved: &mut Vec<String>,
) -> Result<(), RpcError> {
    for (key, value) in values.iter_mut() {
        let Some(text) = value.as_str().filter(|text| is_secret(text)) else {
            continue;
        };
        let name = secret_name(server, key);
        if store.contains(&name).map_err(RpcError::secret_store)? {
            return Err(secret_taken(&name, file));
        }
        store.set(&name, text).map_err(RpcError::secret_store)?;
        saved.push(name.clone());
        *value = Value::String(format!("{OPENING}{name}{CLOSING}"));
    }
    Ok(())
}

fn secret_taken(name: &str, file: &Path) -> RpcError {
    RpcError::new(
        code::NAME_TAKEN,
        format!("A secret named `{name}` is already saved. Delete it first."),
    )
    .with_data(NameTakenData {
        name: name.to_string(),
        file: file.to_path_buf(),
    })
}

fn is_secret(text: &str) -> bool {
    tako_redact::redact(text, &[] as &[&str]) != text
}
