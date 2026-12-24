use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tako_platform::sandbox::{PathRule, terminal_devices};
use tako_protocol::home::SOCKET_FILE;

pub const PROFILE_FILE: &str = "sandbox.sb";
pub const TMP_FOLDER: &str = "tmp";
const HIDDEN: [&str; 6] = [
    ".ssh",
    ".aws",
    ".config/gh",
    ".config/glab-cli",
    "Library/Application Support/glab-cli",
    ".gnupg",
];
pub const CARGO_LOGINS: [&str; 2] = [".cargo/credentials.toml", ".cargo/credentials"];
const ZSH_TMP_PREFIX: &str = "zsh";

pub fn hidden(home: &Path, tako_home: &Path) -> Vec<PathRule> {
    let mut hidden: Vec<PathRule> = HIDDEN
        .iter()
        .map(|folder| PathRule::Folder(home.join(folder)))
        .collect();
    hidden.extend(CARGO_LOGINS.map(|file| PathRule::File(home.join(file))));
    hidden.push(PathRule::Folder(tako_home.to_path_buf()));
    hidden.push(terminal_devices());
    hidden
}

pub fn takods_socket(tako_home: &Path) -> PathBuf {
    tako_home.join(SOCKET_FILE)
}

pub fn metadata_folders(tako_home: &Path, readable: &[PathBuf]) -> Vec<PathBuf> {
    let folders: BTreeSet<PathBuf> = readable
        .iter()
        .filter(|path| path.starts_with(tako_home))
        .flat_map(|path| path.ancestors().skip(1))
        .filter(|folder| folder.starts_with(tako_home))
        .map(Path::to_path_buf)
        .collect();
    folders.into_iter().collect()
}

pub fn temp_env(tmp: &Path) -> Vec<(String, String)> {
    vec![
        ("TMPDIR".to_string(), tmp.to_string_lossy().into_owned()),
        (
            "TMPPREFIX".to_string(),
            tmp.join(ZSH_TMP_PREFIX).to_string_lossy().into_owned(),
        ),
    ]
}
