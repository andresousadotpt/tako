use std::time::{Duration, Instant};

use tako_terminal::{GhosttyCore, GridSize, Screen, Scroll, TerminalCore};

use crate::support::SIZE;

const PIECES: [&[u8]; 12] = [
    b"\x1b[",
    b"\x1b]",
    b"\x1bP",
    b"\x1b_G",
    b";",
    b"?",
    b"h",
    b"m",
    b"\x1b\\",
    b"\r\n",
    b"65535",
    "\u{1f469}\u{200d}\u{1f4bb}".as_bytes(),
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(limit).unwrap()).unwrap()
    }

    fn output(&mut self) -> Vec<u8> {
        let mut output = Vec::new();
        for _ in 0..self.below(400) {
            if self.below(2) == 0 {
                output.extend_from_slice(PIECES[self.below(PIECES.len())]);
            } else {
                output.push(self.next().to_le_bytes()[0]);
            }
        }
        output
    }
}

fn feed_random_output(time: Duration) {
    let mut random = Random(0x7a6b_5c4d_3e2f_1a0b);
    let mut core = GhosttyCore::new(SIZE).unwrap();
    let mut screen = Screen::default();
    let started = Instant::now();
    while started.elapsed() < time {
        core.feed(&random.output());
        match random.below(20) {
            0 => {
                core.resize(GridSize {
                    columns: u16::try_from(random.below(200)).unwrap(),
                    rows: u16::try_from(random.below(80)).unwrap(),
                    ..SIZE
                });
            }
            1 => core.scroll(Scroll::Lines(-10)),
            2 => core.read_changed_rows(&mut screen),
            3 => core.compress(),
            4 => {
                if let Ok(snapshot) = core.snapshot() {
                    core = GhosttyCore::restore(&mut &snapshot[..], &mut |_| {}).unwrap();
                }
            }
            _ => {}
        }
    }
}

#[test]
fn random_output_does_not_crash() {
    feed_random_output(Duration::from_millis(500));
}

#[test]
#[ignore = "takes 60 seconds: run it before a release"]
fn random_output_does_not_crash_in_a_minute() {
    feed_random_output(Duration::from_secs(60));
}
