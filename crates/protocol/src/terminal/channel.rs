use std::io::{Chain, Cursor, Read};

use crate::socket::SharedSocket;

pub type TerminalOutput = Chain<Cursor<Vec<u8>>, SharedSocket>;

#[derive(Debug)]
pub struct TerminalChannel {
    snapshot_bytes: u64,
    read_ahead: Vec<u8>,
    socket: SharedSocket,
}

impl TerminalChannel {
    pub(crate) fn new(
        snapshot_bytes: u64,
        read_ahead: Vec<u8>,
        socket: SharedSocket,
    ) -> TerminalChannel {
        TerminalChannel {
            snapshot_bytes,
            read_ahead,
            socket,
        }
    }

    pub fn snapshot_bytes(&self) -> u64 {
        self.snapshot_bytes
    }

    pub fn split(self) -> (TerminalOutput, SharedSocket) {
        let keys = self.socket.clone();
        (Cursor::new(self.read_ahead).chain(self.socket), keys)
    }
}
