use std::time::{Duration, Instant};

use gpui::Keystroke;

use crate::measure::frames::Frame;

pub const KEYS: usize = 500;
const TYPED: &str = "let value = call(first, second);\nif value { return; }\n";

pub fn keys() -> impl Iterator<Item = Keystroke> {
    TYPED.chars().cycle().take(KEYS).map(keystroke)
}

pub fn keystroke(typed: char) -> Keystroke {
    let (key, key_char) = match typed {
        '\n' => ("enter".to_string(), None),
        ' ' => ("space".to_string(), Some(" ".to_string())),
        _ => (typed.to_string(), Some(typed.to_string())),
    };
    Keystroke {
        key,
        key_char,
        ..Keystroke::default()
    }
}

#[derive(Debug, Default)]
pub struct KeyTimes {
    waiting: Vec<Instant>,
    times: Vec<Duration>,
}

impl KeyTimes {
    pub fn pressed(&mut self, at: Instant) {
        self.waiting.push(at);
    }

    pub fn shown_in(&mut self, frames: &[Frame]) {
        for frame in frames {
            let is_shown = |pressed: &mut Instant| *pressed <= frame.draw_start;
            let shown = self.waiting.extract_if(.., is_shown);
            self.times
                .extend(shown.map(|pressed| frame.shown.duration_since(pressed)));
        }
    }

    pub fn finish(self) -> Vec<Duration> {
        self.times
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub count: usize,
    pub median: Duration,
    pub percentile_99: Duration,
    pub slowest: Duration,
}

impl Summary {
    pub fn of(mut times: Vec<Duration>) -> Option<Summary> {
        times.sort();
        let slowest = *times.last()?;
        Some(Summary {
            count: times.len(),
            median: times[times.len() / 2],
            percentile_99: times[times.len() * 99 / 100],
            slowest,
        })
    }

    pub fn as_line(&self) -> String {
        format!(
            "{:.1} ms, median of {} keys, 99th percentile {:.1} ms, slowest {:.1} ms",
            milliseconds(self.median),
            self.count,
            milliseconds(self.percentile_99),
            milliseconds(self.slowest),
        )
    }
}

pub fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.
}

#[cfg(test)]
mod tests {
    use super::*;

    const MILLISECOND: Duration = Duration::from_millis(1);

    #[test]
    fn a_key_waits_for_the_first_frame_drawn_after_it() {
        let start = Instant::now();
        let after = |milliseconds: u32| start + MILLISECOND * milliseconds;
        let frame = |draw_start, shown| Frame {
            draw_start: after(draw_start),
            shown: after(shown),
        };
        let mut times = KeyTimes::default();
        times.pressed(after(10));
        times.pressed(after(20));
        times.shown_in(&[frame(5, 12)]);
        assert!(times.times.is_empty());
        times.shown_in(&[frame(21, 24), frame(40, 44)]);
        assert_eq!(times.finish(), [MILLISECOND * 14, MILLISECOND * 4]);
    }

    #[test]
    fn the_summary_leaves_out_the_slowest_hundredth() {
        let times = (1..=500).rev().map(|count| MILLISECOND * count);
        let summary = Summary::of(times.collect()).unwrap();
        assert_eq!(summary.count, 500);
        assert_eq!(summary.median, MILLISECOND * 251);
        assert_eq!(summary.percentile_99, MILLISECOND * 496);
        assert_eq!(summary.slowest, MILLISECOND * 500);
        assert_eq!(
            summary.as_line(),
            "251.0 ms, median of 500 keys, 99th percentile 496.0 ms, slowest 500.0 ms"
        );
    }

    #[test]
    fn the_keys_type_text_and_line_breaks() {
        let keys: Vec<_> = keys().collect();
        assert_eq!(keys.len(), KEYS);
        assert_eq!(keys[0].key_char.as_deref(), Some("l"));
        assert_eq!(keys[3].key, "space");
        assert!(keys.iter().any(|key| key.key == "enter"));
    }
}
