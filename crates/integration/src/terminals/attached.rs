use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Instant;

use tako_protocol::terminal::{TerminalChannel, TerminalOutput};
use tako_terminal::{GhosttyCore, Screen, TerminalCore};

use crate::WAIT;

pub struct Attached {
    pub snapshot_bytes: u64,
    pub keys: UnixStream,
    output: TerminalOutput,
    core: GhosttyCore,
    screen: Screen,
}

impl Attached {
    pub fn restore(channel: TerminalChannel) -> Attached {
        let snapshot_bytes = channel.snapshot_bytes();
        let (mut output, keys) = channel.split().expect("can't split the channel");
        keys.set_read_timeout(Some(WAIT)).unwrap();
        let mut snapshot = Vec::new();
        output
            .by_ref()
            .take(snapshot_bytes)
            .read_to_end(&mut snapshot)
            .expect("can't read the snapshot");
        let core = GhosttyCore::restore(&mut &snapshot[..], &mut |_| {})
            .expect("can't restore the snapshot");
        Attached {
            snapshot_bytes,
            keys,
            output,
            core,
            screen: Screen::default(),
        }
    }

    pub fn type_text(&mut self, text: &str) {
        self.keys.write_all(text.as_bytes()).expect("can't type");
    }

    pub fn rows(&mut self) -> Vec<String> {
        self.core.read_changed_rows(&mut self.screen);
        let mut rows: Vec<String> = (0..self.screen.rows.len())
            .map(|row| self.screen.row_text(row).trim_end().to_string())
            .collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        rows
    }

    pub fn lines(&mut self) -> u64 {
        self.core.read_changed_rows(&mut self.screen);
        self.screen.scroll.lines
    }

    pub fn wait_for_rows(&mut self, what: &str, is_right: impl Fn(&[String]) -> bool) {
        let started = Instant::now();
        loop {
            let rows = self.rows();
            if is_right(&rows) {
                return;
            }
            assert!(started.elapsed() < WAIT, "{what} didn't show: {rows:?}");
            assert!(
                self.feed_next(),
                "the channel closed before {what}: {rows:?}"
            );
        }
    }

    pub fn read_to_the_end(&mut self) {
        while self.feed_next() {}
    }

    fn feed_next(&mut self) -> bool {
        let mut buffer = vec![0; 64 * 1024];
        match self.output.read(&mut buffer) {
            Ok(0) => false,
            Ok(length) => {
                self.core.feed(&buffer[..length]);
                true
            }
            Err(error) if is_closed(&error) => false,
            Err(error) => panic!("can't read the channel: {error}"),
        }
    }
}

fn is_closed(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::ConnectionReset | ErrorKind::BrokenPipe
    )
}
