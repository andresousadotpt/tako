use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tako_platform::account::Account;
use tako_protocol::Client;
use tako_protocol::types::{ClientKind, SessionId};
use tako_testkit::{FixedSystemProtection, TempHome};
use takod::Config;
use takod::app_check::AppRule;
use tempfile::TempDir;

use crate::connector::{Connector, SocketConnector, StartPolicy};

const ZSH: &str = "/bin/zsh";
const START_POLL: Duration = Duration::from_millis(10);

pub struct RealTakod {
    home: TempHome,
    folders: TempDir,
}

impl RealTakod {
    pub fn start() -> RealTakod {
        let takod = RealTakod {
            home: TempHome::new(),
            folders: tempfile::tempdir().unwrap(),
        };
        let mut config = Config::new(takod.home.path().to_path_buf());
        config.app_rule = AppRule::ThisProcess;
        config.system_protection = Arc::new(FixedSystemProtection::On);
        config.account = Some(takod.account());
        thread::spawn(move || takod::run_until(config, std::future::pending()));
        while Client::connect(&takod.home.socket_path()).is_err() {
            thread::sleep(START_POLL);
        }
        takod
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        let folder = self.folders.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn account(&self) -> Account {
        let home = self.folder("home");
        fs::write(home.join(".zshrc"), "").unwrap();
        Account {
            name: "example".to_string(),
            home,
            shell: PathBuf::from(ZSH),
            temp_folder: None,
            ssh_agent: None,
            locale: "en_US.UTF-8".to_string(),
        }
    }

    pub fn open_session(&self, folder: PathBuf) -> SessionId {
        let client = Client::connect(&self.home.socket_path()).unwrap();
        client.hello(ClientKind::Test).unwrap();
        client.open_session(vec![folder]).unwrap().session
    }

    pub fn connector(&self) -> Arc<dyn Connector> {
        let socket = self.home.socket_path();
        Arc::new(SocketConnector::new(socket, StartPolicy::Never))
    }
}
