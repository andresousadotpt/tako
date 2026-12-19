use std::path::PathBuf;
use std::time::Duration;

use crate::peer;

pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Config {
    pub home: PathBuf,
    pub user_id: u32,
    pub hello_timeout: Duration,
}

impl Config {
    pub fn new(home: PathBuf) -> Config {
        Config {
            home,
            user_id: peer::own_user_id(),
            hello_timeout: HELLO_TIMEOUT,
        }
    }
}
