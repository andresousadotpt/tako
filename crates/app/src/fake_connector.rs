use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use tako_app::terminal::Channel;
use tako_protocol::Takod;
use tako_protocol::socket::SharedSocket;
use tako_protocol::terminal::GridSize;
use tako_protocol::types::TerminalId;
use tako_terminal::{GhosttyCore, TerminalCore};
use tako_testkit::FakeTakod;

use crate::connector::{Connector, StartError};
use crate::theme;

pub struct FakeShell {
    pub size: GridSize,
    pub socket: UnixStream,
}

pub struct FakeConnector {
    pub takod: Arc<FakeTakod>,
    pub reachable: AtomicBool,
    pub starts: AtomicU32,
    pub attaches: AtomicU32,
    pub refuses_terminals: AtomicBool,
    outputs: Mutex<HashMap<String, Vec<u8>>>,
    shells: Mutex<Vec<FakeShell>>,
}

impl Connector for FakeConnector {
    fn connect(&self) -> Result<Arc<dyn Takod>, String> {
        if self.reachable.load(Ordering::SeqCst) {
            Ok(self.takod.clone())
        } else {
            Err("Connection refused".to_string())
        }
    }

    fn start_takod(&self) -> Result<(), StartError> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn attach_terminal(&self, terminal: &TerminalId, size: GridSize) -> Result<Channel, String> {
        self.attaches.fetch_add(1, Ordering::SeqCst);
        if self.refuses_terminals.load(Ordering::SeqCst) {
            return Err("Connection refused".to_string());
        }
        let output = self.outputs.lock().unwrap().get(&terminal.0).cloned();
        let snapshot = snapshot_of(&output.unwrap_or_default(), size);
        let (app, takod) = UnixStream::pair().map_err(|error| error.to_string())?;
        let app = SharedSocket::from(app);
        self.shells.lock().unwrap().push(FakeShell {
            size,
            socket: takod,
        });
        let snapshot_bytes = snapshot.len() as u64;
        let output = Cursor::new(snapshot).chain(app.clone());
        Ok(Channel::new(snapshot_bytes, Box::new(output), app))
    }
}

impl FakeConnector {
    pub fn new(takod: Arc<FakeTakod>, reachable: bool) -> FakeConnector {
        FakeConnector {
            takod,
            reachable: AtomicBool::new(reachable),
            starts: AtomicU32::new(0),
            attaches: AtomicU32::new(0),
            refuses_terminals: AtomicBool::new(false),
            outputs: Mutex::default(),
            shells: Mutex::default(),
        }
    }

    pub fn set_output(&self, terminal: &str, output: &str) {
        self.outputs
            .lock()
            .unwrap()
            .insert(terminal.to_string(), output.as_bytes().to_vec());
    }

    pub fn last_shell<R>(&self, read: impl FnOnce(&mut FakeShell) -> R) -> R {
        read(
            self.shells
                .lock()
                .unwrap()
                .last_mut()
                .expect("the app attached to no terminal"),
        )
    }

    pub fn close_shells(&self) {
        self.shells.lock().unwrap().clear();
    }
}

fn snapshot_of(output: &[u8], size: GridSize) -> Vec<u8> {
    let mut core = GhosttyCore::new(size).expect("can't make a terminal");
    core.set_colors(&theme::terminal_colors_of(&theme::palette::LIGHT, false));
    core.feed(output);
    core.snapshot().expect("can't take the snapshot")
}
