use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tako_protocol::Client;
use tako_protocol::index::RootState;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

use crate::{TestTakod, WAIT};

const POLL: Duration = Duration::from_millis(20);
pub const YOURS: &str = "---\nby: you\nat: 2026-12-28T19:04:05Z\nrepo: github.com/example/sync-service\ncode:\n    - src/routes/sync.ts\nconcepts:\n    - idempotency\nsession: add-retry\n---\n\n# Idempotency keys\n\nA retry sends the same write again.\n";
pub const FROM_A_BOT: &str = "---\nby: bot\nname: PR watcher\nat: 2026-12-20T08:00:00Z\nrepo: github.com/example/web\ncode:\n    - src/routes\n---\n\n# Merge api first\n\nThe web retry waits on api.\n";
pub const BROKEN: &str =
    "---\nby: you\nrepo: [github.com\n---\n\n# Half a link\n\nThe retry note I still edit.\n";

pub struct Notes {
    home: Arc<TempHome>,
    cache: tempfile::TempDir,
}

impl Notes {
    pub fn new(files: &[(&str, &str)]) -> Notes {
        let home = TempHome::new();
        fs::create_dir_all(home.path().join("notes")).unwrap();
        for (name, text) in files {
            write(home.path(), name, text);
        }
        Notes {
            home: Arc::new(home),
            cache: tempfile::tempdir().unwrap(),
        }
    }

    pub fn cache(&self) -> PathBuf {
        self.cache.path().join("tako")
    }

    pub fn start(&self) -> (TestTakod, Client) {
        let cache = self.cache();
        let takod = TestTakod::start_shared(Arc::clone(&self.home), move |config| {
            config.cache = cache;
        });
        let app = takod.connect_as(ClientKind::App);
        wait_for("the walk", || {
            let roots = app.index_status().unwrap().roots;
            let is_ready = !roots.is_empty();
            let is_ready = is_ready && roots.iter().all(|root| root.state == RootState::Ready);
            is_ready.then_some(())
        });
        (takod, app)
    }

    pub fn home(&self) -> &Path {
        self.home.path()
    }

    pub fn write(&self, name: &str, text: &str) {
        write(self.home.path(), name, text);
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.home.path().join("notes").join(name)
    }
}

fn write(home: &Path, name: &str, text: &str) {
    let path = home.join("notes").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn wait_for<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(started.elapsed() < WAIT, "{what} didn't happen in time");
        thread::sleep(POLL);
    }
}
