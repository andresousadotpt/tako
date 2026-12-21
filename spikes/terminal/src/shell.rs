use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;

use anyhow::Result;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::screen::GridSize;

const CHUNK_BYTES: usize = 64 * 1024;
pub const PROMPT: &str = "$";

pub struct Shell {
    keys: UnixStream,
    child: Box<dyn Child + Send + Sync>,
    _pty: Box<dyn MasterPty + Send>,
}

impl Shell {
    pub fn start(
        size: GridSize,
        on_output: impl FnMut(Vec<u8>) -> bool + Send + 'static,
    ) -> Result<Self> {
        let pair = native_pty_system().openpty(PtySize {
            rows: size.rows,
            cols: size.columns,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        let child = pair.slave.spawn_command(clean_zsh())?;
        drop(pair.slave);

        let (app_end, daemon_end) = UnixStream::pair()?;
        forward(pair.master.try_clone_reader()?, daemon_end.try_clone()?);
        forward(daemon_end, pair.master.take_writer()?);
        deliver(app_end.try_clone()?, on_output);
        Ok(Self {
            keys: app_end,
            child,
            _pty: pair.master,
        })
    }

    pub fn send(&self, bytes: &[u8]) {
        (&self.keys)
            .write_all(bytes)
            .expect("can't write to the shell");
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.keys.shutdown(Shutdown::Both).ok();
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn clean_zsh() -> CommandBuilder {
    let mut command = CommandBuilder::new("/bin/zsh");
    command.args(["-f", "-i"]);
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    command.env("LANG", "en_US.UTF-8");
    command.env("PS1", format!("{PROMPT} "));
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    command.env("HTOPRC", folder.join("target/htoprc"));
    command.cwd(folder);
    command
}

fn forward(mut from: impl Read + Send + 'static, mut to: impl Write + Send + 'static) {
    thread::spawn(move || {
        let mut chunk = vec![0; CHUNK_BYTES];
        while let Ok(length @ 1..) = from.read(&mut chunk) {
            if to.write_all(&chunk[..length]).is_err() {
                break;
            }
        }
    });
}

fn deliver(mut from: UnixStream, mut on_output: impl FnMut(Vec<u8>) -> bool + Send + 'static) {
    thread::spawn(move || {
        let mut chunk = vec![0; CHUNK_BYTES];
        while let Ok(length @ 1..) = from.read(&mut chunk) {
            if !on_output(chunk[..length].to_vec()) {
                break;
            }
        }
    });
}
