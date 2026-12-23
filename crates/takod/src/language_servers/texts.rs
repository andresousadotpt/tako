use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tako_protocol::RpcError;

use super::documents::Document;
use super::pool::ServerKey;
use crate::clients::ConnectionId;

#[derive(Debug, Clone)]
pub struct OpenText {
    pub path: PathBuf,
    pub key: ServerKey,
    pub connection: ConnectionId,
    pub opening: u64,
    pub document: Document,
}

#[derive(Debug, Default)]
pub struct Texts {
    by_file: HashMap<PathBuf, OpenText>,
    openings: u64,
}

impl Texts {
    pub fn open(
        &mut self,
        key: &ServerKey,
        file: &Path,
        path: PathBuf,
        connection: ConnectionId,
        document: Document,
    ) {
        self.openings += 1;
        let text = OpenText {
            path,
            key: key.clone(),
            connection,
            opening: self.openings,
            document,
        };
        self.by_file.insert(file.to_path_buf(), text);
    }

    pub fn at(&mut self, path: &Path) -> Result<(&PathBuf, &mut OpenText), RpcError> {
        self.by_file
            .iter_mut()
            .find(|(_, text)| text.path == path)
            .ok_or_else(|| RpcError::not_found("open text", &path.display().to_string()))
    }

    pub fn get(&self, file: &Path) -> Option<&OpenText> {
        self.by_file.get(file)
    }

    pub fn close(&mut self, file: &Path) -> Option<OpenText> {
        self.by_file.remove(file)
    }

    pub fn of_server(&self, key: &ServerKey) -> Vec<(PathBuf, OpenText)> {
        self.by_file
            .iter()
            .filter(|(_, text)| text.key == *key)
            .map(|(file, text)| (file.clone(), text.clone()))
            .collect()
    }

    pub fn of_connection(&self, connection: ConnectionId) -> Vec<PathBuf> {
        self.by_file
            .iter()
            .filter(|(_, text)| text.connection == connection)
            .map(|(file, _)| file.clone())
            .collect()
    }

    pub fn forget_server(&mut self, key: &ServerKey) {
        self.by_file.retain(|_, text| text.key != *key);
    }
}
