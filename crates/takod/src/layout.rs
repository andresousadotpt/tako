use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use crate::atomic;
use crate::error::ServeError;

pub const FOLDER_MODE: u32 = 0o700;
pub const SETTINGS_FILE: &str = "settings.yaml";
pub const MCP_FILE: &str = "mcp.json";
pub const NEW_SETTINGS: &str =
    "# tako settings: https://github.com/andresousadotpt/tako/blob/main/docs/product/settings.md\n";
pub const NEW_MCP: &str = "{\"mcpServers\": {}}\n";

pub const FOLDERS: [&str; 15] = [
    "agents",
    "skills",
    "arms",
    "loops",
    "bots",
    "bots/faces",
    "schedules",
    "memory",
    "notes",
    "practice",
    "learner",
    "repos",
    "usage",
    "sessions",
    "crashes",
];

pub fn settings_path(home: &Path) -> PathBuf {
    home.join(SETTINGS_FILE)
}

pub fn create(home: &Path) -> Result<(), ServeError> {
    for folder in FOLDERS {
        create_folder(&home.join(folder))?;
    }
    create_file(&home.join(MCP_FILE), NEW_MCP)?;
    create_file(&settings_path(home), NEW_SETTINGS)
}

pub fn create_folder(path: &Path) -> Result<(), ServeError> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(path)
        .map_err(|error| ServeError::Layout(path.to_path_buf(), error))
}

fn create_file(path: &Path, contents: &str) -> Result<(), ServeError> {
    atomic::create_if_missing(path, contents.as_bytes())
        .map(|_| ())
        .map_err(|error| ServeError::Layout(path.to_path_buf(), error))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn makes_every_folder_and_file() {
        let home = tempfile::tempdir().unwrap();
        create(home.path()).unwrap();
        for folder in FOLDERS {
            assert!(home.path().join(folder).is_dir(), "{folder} is missing");
        }
        let mcp = fs::read_to_string(home.path().join(MCP_FILE)).unwrap();
        assert_eq!(mcp, NEW_MCP);
        let settings = fs::read_to_string(settings_path(home.path())).unwrap();
        assert_eq!(settings, NEW_SETTINGS);
    }

    #[test]
    fn the_new_mcp_file_is_valid_json() {
        let mcp: serde_json::Value = serde_json::from_str(NEW_MCP).unwrap();
        assert_eq!(mcp, serde_json::json!({"mcpServers": {}}));
    }

    #[test]
    fn keeps_every_file_that_exists() {
        let home = tempfile::tempdir().unwrap();
        fs::write(settings_path(home.path()), "appearance: dark\n").unwrap();
        fs::create_dir(home.path().join("notes")).unwrap();
        fs::write(home.path().join("notes/idea.md"), "# Idea\n").unwrap();
        create(home.path()).unwrap();
        let settings = fs::read_to_string(settings_path(home.path())).unwrap();
        assert_eq!(settings, "appearance: dark\n");
        let note = fs::read_to_string(home.path().join("notes/idea.md")).unwrap();
        assert_eq!(note, "# Idea\n");
    }
}
