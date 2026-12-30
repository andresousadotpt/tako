use std::thread;
use std::time::{Duration, Instant};

use tokio::sync::{Mutex, oneshot, watch};

use super::env::{AgentEnv, AgentEnvSetup};

const STAYS_FRESH: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub struct YourPath {
    known: watch::Sender<Option<Known>>,
    one_read_at_a_time: Mutex<()>,
}

#[derive(Debug, Clone)]
struct Known {
    env: AgentEnv,
    read_from: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub env: AgentEnv,
    pub has_changed: bool,
}

impl Known {
    fn answers(&self, asked_at: Instant) -> bool {
        self.read_from.is_some_and(|read_from| {
            let is_fresh = !self.env.lacks_your_shells_path && read_from.elapsed() < STAYS_FRESH;
            read_from >= asked_at || is_fresh
        })
    }
}

impl Default for YourPath {
    fn default() -> YourPath {
        YourPath {
            known: watch::Sender::new(None),
            one_read_at_a_time: Mutex::new(()),
        }
    }
}

impl YourPath {
    pub async fn get(&self) -> AgentEnv {
        let mut receiver = self.known.subscribe();
        match receiver.wait_for(Option::is_some).await {
            Ok(known) => known
                .as_ref()
                .map(|known| known.env.clone())
                .unwrap_or_default(),
            Err(_) => AgentEnv::default(),
        }
    }

    pub fn set(&self, env: AgentEnv) {
        self.set_read_from(Instant::now(), env);
    }

    fn set_read_from(&self, started_at: Instant, env: AgentEnv) {
        let read_from = Some(started_at);
        self.known.send_replace(Some(Known { env, read_from }));
    }

    pub fn use_until_the_first_read(&self, env: AgentEnv) {
        self.known.send_if_modified(|known| {
            let is_first = known.is_none();
            if is_first {
                *known = Some(Known {
                    env,
                    read_from: None,
                });
            }
            is_first
        });
    }

    pub async fn read(&self, setup: AgentEnvSetup) -> Read {
        let asked_at = Instant::now();
        let _one_at_a_time = self.one_read_at_a_time.lock().await;
        if let Some(known) = self.known().filter(|known| known.answers(asked_at)) {
            return Read {
                env: known.env,
                has_changed: false,
            };
        }
        let started_at = Instant::now();
        let read = on_its_own_thread(move || AgentEnv::read(&setup)).await;
        let before = self.known().map(|known| known.env);
        let env = match &before {
            Some(before) if read.lacks_your_shells_path && !before.lacks_your_shells_path => {
                before.clone()
            }
            _ => read,
        };
        self.set_read_from(started_at, env.clone());
        Read {
            has_changed: before.is_some_and(|before| before != env),
            env,
        }
    }

    fn known(&self) -> Option<Known> {
        self.known.borrow().clone()
    }
}

async fn on_its_own_thread(read: impl FnOnce() -> AgentEnv + Send + 'static) -> AgentEnv {
    let (sender, receiver) = oneshot::channel();
    thread::spawn(move || sender.send(read()));
    receiver.await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    struct Shell {
        folder: tempfile::TempDir,
    }

    impl Shell {
        fn new(body: &str) -> Shell {
            let shell = Shell {
                folder: tempfile::tempdir().unwrap(),
            };
            shell.now(body);
            shell
        }

        fn now(&self, body: &str) {
            let path = self.folder.path().join("shell");
            let counts = self.folder.path().join("reads").display().to_string();
            let next = self.folder.path().join("next-shell");
            fs::write(
                &next,
                format!("#!/bin/sh\n[ \"$2\" = -i ] || exit 1\necho read >> {counts}\n{body}\n"),
            )
            .unwrap();
            fs::set_permissions(&next, fs::Permissions::from_mode(0o755)).unwrap();
            fs::rename(next, path).unwrap();
        }

        fn setup(&self) -> AgentEnvSetup {
            AgentEnvSetup {
                shell: Some(self.folder.path().join("shell")),
                launch_path: "/usr/bin".into(),
                user_home: None,
            }
        }

        fn reads(&self) -> usize {
            let reads = fs::read_to_string(self.folder.path().join("reads"));
            reads.unwrap_or_default().lines().count()
        }
    }

    #[tokio::test]
    async fn a_failed_read_is_tried_again_at_once() {
        let shell = Shell::new("exit 1");
        let your_path = YourPath::default();
        let first = your_path.read(shell.setup()).await;
        assert!(first.env.lacks_your_shells_path);
        assert!(!first.has_changed);
        shell.now("echo tako-path:/login/bin");
        let second = your_path.read(shell.setup()).await;
        assert_eq!(second.env.path, "/login/bin");
        assert!(second.has_changed);
        assert_eq!(your_path.get().await, second.env);
    }

    #[tokio::test]
    async fn a_fresh_path_isnt_read_again() {
        let shell = Shell::new("echo tako-path:/login/bin");
        let your_path = YourPath::default();
        your_path.read(shell.setup()).await;
        let again = your_path.read(shell.setup()).await;
        assert_eq!(again.env.path, "/login/bin");
        assert_eq!(shell.reads(), 1);
    }

    #[tokio::test]
    async fn readers_who_ask_during_a_read_share_the_next_one() {
        let shell = Shell::new("/bin/sleep 0.3\nexit 1");
        let your_path = YourPath::default();
        let read = || your_path.read(shell.setup());
        let (one, two, three) = tokio::join!(read(), read(), read());
        assert_eq!(one.env, two.env);
        assert_eq!(two.env, three.env);
        assert_eq!(shell.reads(), 2);
    }

    #[tokio::test]
    async fn a_read_from_before_the_question_is_no_answer() {
        let shell = Shell::new("/bin/sleep 0.3\nexit 1");
        let your_path = YourPath::default();
        let ask_later = async {
            while shell.reads() == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            shell.now("echo tako-path:/login/bin");
            your_path.read(shell.setup()).await
        };
        let (before, after) = tokio::join!(your_path.read(shell.setup()), ask_later);
        assert!(before.env.lacks_your_shells_path);
        assert_eq!(after.env.path, "/login/bin");
        assert!(after.has_changed);
    }

    #[tokio::test]
    async fn the_first_read_replaces_the_path_used_until_then() {
        let shell = Shell::new("echo tako-path:/login/bin");
        let your_path = YourPath::default();
        let until_then = AgentEnv::without_your_shell(&shell.setup());
        your_path.use_until_the_first_read(until_then.clone());
        assert_eq!(your_path.get().await, until_then);
        assert!(your_path.read(shell.setup()).await.has_changed);
        your_path.use_until_the_first_read(until_then);
        assert_eq!(your_path.get().await.path, "/login/bin");
    }

    #[tokio::test]
    async fn a_path_that_worked_outlives_a_failed_read() {
        let shell = Shell::new("exit 1");
        let your_path = YourPath::default();
        let worked = AgentEnv {
            path: "/login/bin".into(),
            ..AgentEnv::default()
        };
        let long_ago = Instant::now().checked_sub(STAYS_FRESH);
        your_path.known.send_replace(Some(Known {
            env: worked.clone(),
            read_from: long_ago,
        }));
        let read = your_path.read(shell.setup()).await;
        assert_eq!(shell.reads(), 1);
        assert_eq!((read.env, read.has_changed), (worked, false));
    }
}
