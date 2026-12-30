use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::download::Download;
use super::env::{AgentEnv, is_executable};
use super::manifest::MANIFEST_FILE;
use super::profile::DEFAULT_VERSION_ARGS;
use super::version::{self, VERSION_LIMIT};

pub const NODE: &str = "node";
pub const NPM: &str = "npm";
pub const NODE_FOLDER: &str = "node";
pub const OLDEST_NODE: &str = "22.0.0";
pub const PINNED: &str = "26.15.1";
pub const PINNED_BYTES: u64 = 30_760_312;
const PINNED_SHA256: &str = "6c0bb15defe2f5ce840456c1fbb47a9e53a5783ae6a6da0014b73bb81f0d2d20";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Yours(PathBuf),
    Takos(PathBuf),
    Missing,
}

impl Node {
    pub fn program(self) -> Option<PathBuf> {
        match self {
            Node::Yours(program) | Node::Takos(program) => Some(program),
            Node::Missing => None,
        }
    }
}

pub fn pinned() -> Download {
    let name = format!("node-v{PINNED}-darwin-arm64");
    Download {
        url: format!("https://nodejs.org/dist/v{PINNED}/{name}.tar.xz"),
        sha256: PINNED_SHA256.to_string(),
        program: Path::new(&name).join("bin").join(NODE),
    }
}

pub fn folder(home: &Path) -> PathBuf {
    home.join(NODE_FOLDER).join(PINNED)
}

pub fn to_run(home: &Path, env: &AgentEnv) -> Node {
    match env.find(Path::new(NODE)) {
        Some(program) if is_new_enough(&program, env) => Node::Yours(program),
        _ => takos(home),
    }
}

pub fn to_install(home: &Path, env: &AgentEnv) -> Node {
    match to_run(home, env) {
        Node::Yours(_) if env.find(Path::new(NPM)).is_none() => takos(home),
        node => node,
    }
}

pub fn env_for_npm(home: &Path, env: &AgentEnv) -> AgentEnv {
    match to_install(home, env) {
        Node::Takos(program) => AgentEnv {
            path: with_folder_first(program.parent(), &env.path),
            ..env.clone()
        },
        Node::Yours(_) | Node::Missing => env.clone(),
    }
}

fn takos(home: &Path) -> Node {
    let folder = folder(home);
    let program = folder.join(pinned().program);
    if folder.join(MANIFEST_FILE).is_file() && is_executable(&program) {
        Node::Takos(program)
    } else {
        Node::Missing
    }
}

fn is_new_enough(program: &Path, env: &AgentEnv) -> bool {
    let args = DEFAULT_VERSION_ARGS.map(String::from);
    version::printed_by(program, &args, &env.path, VERSION_LIMIT)
        .and_then(|printed| version::number_in(&printed))
        .is_none_or(|version| !version::is_older(&version, OLDEST_NODE))
}

fn with_folder_first(folder: Option<&Path>, path: &OsString) -> OsString {
    let folders = folder
        .map(Path::to_path_buf)
        .into_iter()
        .chain(env::split_paths(path));
    env::join_paths(folders).unwrap_or_else(|_| path.clone())
}

#[cfg(test)]
pub mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    pub fn install_takos_node(home: &Path) -> PathBuf {
        let program = folder(home).join(pinned().program);
        script(&program, "echo v26.15.1");
        fs::write(folder(home).join(MANIFEST_FILE), "{}").unwrap();
        program
    }

    fn script(path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
    }

    fn env_with(folder: &Path) -> AgentEnv {
        AgentEnv {
            path: folder.as_os_str().to_os_string(),
            ..AgentEnv::default()
        }
    }

    #[test]
    fn your_node_comes_first_when_its_new_enough() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let takos = install_takos_node(home.path());
        let yours = bin.path().join(NODE);
        let env = env_with(bin.path());
        assert_eq!(to_run(home.path(), &env), Node::Takos(takos.clone()));
        script(&yours, "echo v22.0.0");
        assert_eq!(to_run(home.path(), &env), Node::Yours(yours.clone()));
        script(&yours, "echo v20.19.0");
        assert_eq!(to_run(home.path(), &env), Node::Takos(takos));
    }

    #[test]
    fn npm_runs_on_takos_node_when_you_have_no_npm() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        script(&bin.path().join(NODE), "echo v24.0.0");
        let env = env_with(bin.path());
        assert_eq!(to_install(home.path(), &env), Node::Missing);
        let takos = install_takos_node(home.path());
        assert_eq!(to_install(home.path(), &env), Node::Takos(takos.clone()));
        let path = env_for_npm(home.path(), &env).path;
        let first = env::split_paths(&path).next();
        assert_eq!(first.as_deref(), takos.parent());
        script(&bin.path().join(NPM), "");
        assert_eq!(env_for_npm(home.path(), &env), env);
    }

    #[test]
    fn an_unfinished_node_doesnt_count() {
        let home = tempfile::tempdir().unwrap();
        let program = install_takos_node(home.path());
        fs::remove_file(folder(home.path()).join(MANIFEST_FILE)).unwrap();
        assert!(program.is_file());
        assert_eq!(to_run(home.path(), &AgentEnv::default()), Node::Missing);
    }
}
