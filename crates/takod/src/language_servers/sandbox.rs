use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tako_platform::sandbox::{
    Command, PathRule, Sandbox, SandboxPolicy, SandboxState, device_writes,
};
use tako_protocol::language_server::Language;
use tako_protocol::storage::RepoId;
use tempfile::TempDir;

use super::cargo_fetch::CargoFetch;
use super::cargo_folder;
use super::program_files::LibrarySource;
use super::reach::Reach;
use super::rust_projects::RustProjects;
use crate::agents::env::AgentEnv;
use crate::agents::start::StartPlan;
use crate::sandbox_rules::{
    PROFILE_FILE, TMP_FOLDER, hidden, metadata_folders, takods_socket, temp_env,
};

const CARGO: &str = "cargo";
const YOUR_CARGO_SETTINGS: [&str; 2] = [".cargo/config", ".cargo/config.toml"];
const CARGO_LOCK: &str = "Cargo.lock";
const TARGET: &str = "target";
const RUST_ANALYZER_TARGET: &str = "rust-analyzer";
const TEMP_PREFIX: &str = "tako-language-server-";
const TYPESCRIPT_PROJECTS: [&str; 2] = ["tsconfig.json", "jsconfig.json"];
const NOT_AVAILABLE: &str = "tako's sandbox isn't available.";

pub struct Place<'a> {
    pub language: Language,
    pub repo: &'a RepoId,
    pub reach: &'a Reach,
    pub open_files: &'a [PathBuf],
    pub repo_code: bool,
    pub libraries: &'a LibrarySource,
    pub fetch_limit: Duration,
}

#[derive(Debug, Clone)]
pub struct SandboxedPlan {
    pub plan: StartPlan,
    pub own_folder: Arc<TempDir>,
    pub root: PathBuf,
    pub fetch: Option<Arc<CargoFetch>>,
    pub projects: Option<RustProjects>,
}

struct Folders {
    home: PathBuf,
    tako_home: PathBuf,
    own: PathBuf,
}

struct Cargo {
    folder: PathBuf,
    projects: RustProjects,
    locks: Vec<PathBuf>,
    targets: Vec<PathBuf>,
}

pub fn wrap(
    backend: &dyn Sandbox,
    tako_home: &Path,
    place: &Place<'_>,
    plan: StartPlan,
) -> Result<SandboxedPlan, String> {
    if let SandboxState::Missing(reason) = backend.check() {
        tracing::warn!(reason, "no sandbox for a language server");
        return Err(NOT_AVAILABLE.to_string());
    }
    let own_folder = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .tempdir()
        .map_err(|error| error.to_string())?;
    let folders = folders(tako_home, own_folder.path()).map_err(|error| error.to_string())?;
    let cargo = match place.language {
        Language::Rust => Some(prepare_cargo(&folders, place).map_err(|error| error.to_string())?),
        Language::Typescript => None,
    };
    let fetch = cargo
        .as_ref()
        .and_then(|cargo| fetch_for(cargo, place, &plan, &folders.home))
        .map(Arc::new);
    let root = if place.reach.has_only_open_files() {
        folders.own.join(TMP_FOLDER)
    } else {
        place.reach.folder.clone()
    };
    let projects = cargo.as_ref().map(|cargo| cargo.projects.clone());
    let policy = policy_for(&folders, place, cargo);
    let StartPlan {
        program,
        args,
        env,
        meta,
    } = plan;
    let command = Command { program, args, env };
    let wrapped = backend
        .wrap(command, &policy)
        .map_err(|error| error.to_string())?;
    Ok(SandboxedPlan {
        plan: StartPlan {
            program: wrapped.program,
            args: wrapped.args,
            env: wrapped.env,
            meta,
        },
        own_folder: Arc::new(own_folder),
        root,
        fetch,
        projects,
    })
}

fn folders(tako_home: &Path, own_folder: &Path) -> io::Result<Folders> {
    let home = env::home_dir().ok_or_else(|| io::Error::other("you have no home folder"))?;
    let folders = Folders {
        home: fs::canonicalize(home)?,
        tako_home: fs::canonicalize(tako_home)?,
        own: fs::canonicalize(own_folder)?,
    };
    fs::create_dir(folders.own.join(TMP_FOLDER))?;
    Ok(folders)
}

fn fetch_for(
    cargo: &Cargo,
    place: &Place<'_>,
    plan: &StartPlan,
    home: &Path,
) -> Option<CargoFetch> {
    let LibrarySource::Fetched { settings } = place.libraries else {
        return None;
    };
    if cargo.projects.cargo.is_empty() {
        return None;
    }
    let path = path_of(plan);
    let program = AgentEnv {
        path: path.clone(),
        ..AgentEnv::default()
    }
    .find(Path::new(CARGO))?;
    Some(CargoFetch {
        cargo: program,
        path,
        cargo_folder: cargo.folder.clone(),
        projects: cargo.projects.cargo.clone(),
        repo_settings: settings.clone(),
        your_settings: YOUR_CARGO_SETTINGS
            .map(|file| home.join(file))
            .into_iter()
            .filter(|file| file.is_file())
            .take(1)
            .collect(),
        limit: place.fetch_limit,
        fetched: Mutex::default(),
    })
}

fn path_of(plan: &StartPlan) -> OsString {
    plan.env
        .iter()
        .find(|(name, _)| name == "PATH")
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}

fn policy_for(folders: &Folders, place: &Place<'_>, cargo: Option<Cargo>) -> SandboxPolicy {
    let tmp = folders.own.join(TMP_FOLDER);
    let mut writes = vec![PathRule::Folder(tmp.clone())];
    writes.extend(device_writes());
    let mut readable = vec![place.reach.top_folder.clone()];
    let mut env = temp_env(&tmp);
    let mut never_links = Vec::new();
    let mut hidden = hidden(&folders.home, &folders.tako_home);
    if let Some(cargo) = cargo {
        let not_checked = place.reach.missing_files_above();
        hidden.extend(not_checked.into_iter().map(PathRule::File));
        writes.extend(cargo.targets.into_iter().map(PathRule::Folder));
        writes.extend(cargo.locks.iter().cloned().map(PathRule::File));
        env.extend(cargo_env(&cargo.folder));
        readable.push(cargo.folder);
        never_links = cargo.locks;
    }
    readable.retain(|path| path.starts_with(&folders.tako_home));
    SandboxPolicy {
        profile_file: folders.own.join(PROFILE_FILE),
        writes,
        never_links,
        hidden,
        hidden_names: hidden_names(place),
        folders: metadata_folders(&folders.tako_home, &readable),
        readable,
        blocked_sockets: vec![takods_socket(&folders.tako_home)],
        env,
        ..SandboxPolicy::default()
    }
}

fn hidden_names(place: &Place<'_>) -> Vec<String> {
    if place.language == Language::Typescript && place.reach.has_only_open_files() {
        TYPESCRIPT_PROJECTS.map(str::to_string).to_vec()
    } else {
        Vec::new()
    }
}

fn cargo_env(folder: &Path) -> [(String, String); 3] {
    [
        (
            "CARGO_HOME".to_string(),
            folder.to_string_lossy().into_owned(),
        ),
        ("CARGO_NET_OFFLINE".to_string(), "true".to_string()),
        ("RUSTC_WRAPPER".to_string(), String::new()),
    ]
}

fn prepare_cargo(folders: &Folders, place: &Place<'_>) -> io::Result<Cargo> {
    let projects = RustProjects::find(place.reach, place.open_files.to_vec())?;
    let mut targets = Vec::new();
    if place.repo_code {
        for project in &projects.cargo {
            targets.extend(create_target(project)?);
        }
    }
    Ok(Cargo {
        folder: cargo_folder::create(
            &folders.home,
            &folders.tako_home,
            place.repo,
            &place.reach.folder,
        )?,
        locks: projects
            .cargo
            .iter()
            .map(|project| project.join(CARGO_LOCK))
            .collect(),
        targets,
        projects,
    })
}

fn create_target(project: &Path) -> io::Result<Option<PathBuf>> {
    let target = project.join(TARGET);
    let own = target.join(RUST_ANALYZER_TARGET);
    let is_ready = create_real_folder(&target)? && create_real_folder(&own)?;
    Ok(is_ready.then_some(own))
}

fn create_real_folder(path: &Path) -> io::Result<bool> {
    match fs::create_dir(path) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            Ok(fs::symlink_metadata(path)?.is_dir())
        }
        created => created.map(|()| true),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    const HOME: &str = "/Users/example";
    const TAKO: &str = "/Users/example/.tako";
    const OWN: &str = "/private/var/t/tako-language-server-1";

    struct Repo {
        _folder: TempDir,
        top: PathBuf,
    }

    fn repo_with(folders: &[&str]) -> Repo {
        let folder = tempfile::tempdir().unwrap();
        let top = fs::canonicalize(folder.path()).unwrap();
        for inside in folders {
            fs::create_dir_all(top.join(inside)).unwrap();
        }
        Repo {
            _folder: folder,
            top,
        }
    }

    fn policy_in(folder: &str, cargo: Option<Cargo>) -> SandboxPolicy {
        policy_of(
            &Reach::in_a_test(Path::new(folder), None),
            Language::Rust,
            cargo,
        )
    }

    fn policy_of(reach: &Reach, language: Language, cargo: Option<Cargo>) -> SandboxPolicy {
        let folders = Folders {
            home: PathBuf::from(HOME),
            tako_home: PathBuf::from(TAKO),
            own: PathBuf::from(OWN),
        };
        let place = Place {
            language,
            repo: &RepoId("local/abc".to_string()),
            reach,
            open_files: &[],
            repo_code: true,
            libraries: &LibrarySource::default(),
            fetch_limit: Duration::ZERO,
        };
        policy_for(&folders, &place, cargo)
    }

    fn cargo() -> Cargo {
        Cargo {
            folder: PathBuf::from("/Users/example/.tako/cargo/local/abc"),
            projects: RustProjects::default(),
            locks: vec![PathBuf::from("/repos/api/Cargo.lock")],
            targets: vec![PathBuf::from("/repos/api/target/rust-analyzer")],
        }
    }

    #[test]
    fn typescripts_server_writes_only_to_its_temp_folder() {
        let policy = policy_in("/repos/api", None);
        let mut expected = vec![PathRule::Folder(Path::new(OWN).join("tmp"))];
        expected.extend(device_writes());
        assert_eq!(policy.writes, expected);
        assert_eq!(policy.readable, [] as [PathBuf; 0]);
    }

    #[test]
    fn rusts_server_also_writes_the_lock_and_its_target_and_reads_its_cargo_folder() {
        let policy = policy_in("/repos/api", Some(cargo()));
        let lock = PathBuf::from("/repos/api/Cargo.lock");
        assert!(policy.writes.contains(&PathRule::File(lock.clone())));
        assert_eq!(policy.never_links, [lock]);
        let target = PathBuf::from("/repos/api/target/rust-analyzer");
        assert!(policy.writes.contains(&PathRule::Folder(target)));
        let folder = "/Users/example/.tako/cargo/local/abc";
        let writes_there = |rule: &PathRule| rule.path().starts_with(folder);
        assert!(!policy.writes.iter().any(writes_there));
        assert_eq!(policy.readable, [PathBuf::from(folder)]);
        let has =
            |name: &str, value: &str| policy.env.contains(&(name.to_string(), value.to_string()));
        assert!(has("CARGO_HOME", folder));
        assert!(has("CARGO_NET_OFFLINE", "true"));
        assert!(has("RUSTC_WRAPPER", ""));
    }

    #[test]
    fn a_cargo_config_that_comes_later_above_the_folder_stays_hidden() {
        let config = PathRule::File(PathBuf::from("/repos/.cargo/config.toml"));
        assert!(
            policy_in("/repos/api", Some(cargo()))
                .hidden
                .contains(&config)
        );
        assert!(!policy_in("/repos/api", None).hidden.contains(&config));
    }

    #[test]
    fn the_rest_of_tako_stays_hidden_from_a_server_in_an_arms_worktree() {
        let worktree = "/Users/example/.tako/worktrees/r1/s1/writer-1";
        let policy = policy_in(worktree, None);
        assert_eq!(policy.readable, [PathBuf::from(worktree)]);
        assert!(policy.hidden.contains(&PathRule::Folder(TAKO.into())));
        assert_eq!(policy.blocked_sockets, [Path::new(TAKO).join("takod.sock")]);
        assert!(!policy.profile_file.starts_with(Path::new(OWN).join("tmp")));
    }

    #[test]
    fn typescript_finds_no_project_where_only_open_files_count() {
        let names = |only, language| {
            let reach = Reach::in_a_test(Path::new("/Users/example/Downloads"), only);
            policy_of(&reach, language, None).hidden_names
        };
        let only = Some(Vec::new());
        assert_eq!(
            names(only.clone(), Language::Typescript),
            TYPESCRIPT_PROJECTS
        );
        assert_eq!(names(only, Language::Rust), [] as [String; 0]);
        assert_eq!(names(None, Language::Typescript), [] as [String; 0]);
    }

    #[test]
    fn a_target_that_is_a_link_gets_no_writes() {
        let repo = repo_with(&["app", "tool"]);
        let elsewhere = tempfile::tempdir().unwrap();
        symlink(elsewhere.path(), repo.top.join("app/target")).unwrap();
        assert_eq!(create_target(&repo.top.join("app")).unwrap(), None);
        assert!(!elsewhere.path().join(RUST_ANALYZER_TARGET).exists());
        let own = repo.top.join("tool/target/rust-analyzer");
        assert_eq!(create_target(&repo.top.join("tool")).unwrap(), Some(own));
    }
}
