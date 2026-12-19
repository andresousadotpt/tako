use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tako_platform::secrets::{NoStore, SecretStore};

use crate::filevault::{DiskEncryption, FdeSetup};
use crate::peer;

pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
pub const GIT: &str = "/usr/bin/git";
pub const CACHE_IN_HOME: &str = "cache";

#[derive(Debug, Clone)]
pub struct Config {
    pub home: PathBuf,
    pub cache: PathBuf,
    pub user_id: u32,
    pub hello_timeout: Duration,
    pub secrets: Arc<dyn SecretStore>,
    pub git: PathBuf,
    pub disk_encryption: Arc<dyn DiskEncryption>,
}

impl Config {
    pub fn new(home: PathBuf) -> Config {
        Config {
            cache: home.join(CACHE_IN_HOME),
            home,
            user_id: peer::own_user_id(),
            hello_timeout: HELLO_TIMEOUT,
            secrets: Arc::new(NoStore),
            git: PathBuf::from(GIT),
            disk_encryption: Arc::new(FdeSetup),
        }
    }

    pub fn with_cache(mut self, cache: PathBuf) -> Config {
        self.cache = cache;
        self
    }

    pub fn with_secrets(mut self, secrets: Arc<dyn SecretStore>) -> Config {
        self.secrets = secrets;
        self
    }
}
