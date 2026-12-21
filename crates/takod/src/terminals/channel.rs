use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use tako_platform::caller::AuditToken;

use super::inbox::Inbox;
use super::queue::ByteQueue;

const QUEUE_BYTES: usize = 1024 * 1024;
const KEY_BYTES: usize = 16 * 1024;

pub struct Connected {
    pub socket: UnixStream,
    pub read_ahead: Vec<u8>,
    pub app: AuditToken,
}

pub struct Channel {
    output: Arc<ByteQueue>,
    socket: UnixStream,
    keys: Arc<ByteQueue>,
    is_closed: Arc<AtomicBool>,
}

impl Channel {
    pub fn open(
        connected: Connected,
        first: &[u8],
        keys: &Arc<ByteQueue>,
        inbox: &Arc<Inbox>,
    ) -> io::Result<Channel> {
        let output = Arc::new(ByteQueue::new(QUEUE_BYTES));
        output.add(first);
        let channel = Channel {
            output,
            socket: connected.socket,
            keys: Arc::clone(keys),
            is_closed: Arc::default(),
        };
        channel.start_writer(Arc::clone(inbox))?;
        channel.start_reader(connected.read_ahead, connected.app)?;
        Ok(channel)
    }

    pub fn send(&self, bytes: &[u8]) {
        self.output.add(bytes);
    }

    pub fn is_full(&self) -> bool {
        self.output.is_full()
    }

    pub fn finish(&self) {
        self.output.finish();
    }

    fn start_writer(&self, inbox: Arc<Inbox>) -> io::Result<()> {
        let mut socket = self.socket.try_clone()?;
        let output = Arc::clone(&self.output);
        thread::Builder::new()
            .name("terminal-channel-out".to_string())
            .spawn(move || {
                while let Some(bytes) = output.take() {
                    inbox.wake();
                    if socket.write_all(&bytes).is_err() {
                        break;
                    }
                }
                output.close();
                inbox.wake();
                let _ = socket.shutdown(Shutdown::Both);
            })?;
        Ok(())
    }

    fn start_reader(&self, read_ahead: Vec<u8>, app: AuditToken) -> io::Result<()> {
        let mut socket = self.socket.try_clone()?;
        let output = Arc::clone(&self.output);
        let keys = Arc::clone(&self.keys);
        let is_closed = Arc::clone(&self.is_closed);
        thread::Builder::new()
            .name("terminal-channel-in".to_string())
            .spawn(move || {
                keys.add_when_room(&read_ahead, &is_closed);
                pass_on_keys(&mut socket, &app, &keys, &is_closed);
                output.close();
            })?;
        Ok(())
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.is_closed.store(true, Ordering::Release);
        self.keys.wake();
        self.output.close();
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

fn pass_on_keys(
    socket: &mut UnixStream,
    app: &AuditToken,
    keys: &ByteQueue,
    is_closed: &AtomicBool,
) {
    let mut buffer = vec![0; KEY_BYTES];
    loop {
        match socket.read(&mut buffer) {
            Ok(length) if length > 0 => {
                if !is_from(socket, app) {
                    tracing::warn!("closed a terminal channel that another program wrote to");
                    return;
                }
                keys.add_when_room(&buffer[..length], is_closed);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Ok(_) | Err(_) => return,
        }
    }
}

fn is_from(socket: &UnixStream, app: &AuditToken) -> bool {
    AuditToken::of_last_caller(socket.as_fd()).is_ok_and(|caller| caller == *app)
}
