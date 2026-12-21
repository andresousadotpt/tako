use std::io::{self, Chain, Cursor, Read};
use std::os::unix::net::UnixStream;

pub type TerminalOutput = Chain<Cursor<Vec<u8>>, UnixStream>;

#[derive(Debug)]
pub struct TerminalChannel {
    snapshot_bytes: u64,
    read_ahead: Vec<u8>,
    socket: UnixStream,
}

impl TerminalChannel {
    pub(crate) fn new(
        snapshot_bytes: u64,
        read_ahead: Vec<u8>,
        socket: UnixStream,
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

    pub fn split(self) -> io::Result<(TerminalOutput, UnixStream)> {
        let keys = self.socket.try_clone()?;
        Ok((Cursor::new(self.read_ahead).chain(self.socket), keys))
    }
}
