use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default)]
pub struct Stopwatch {
    so_far: Duration,
    since: Option<Instant>,
}

impl Stopwatch {
    pub fn goes_on(&mut self, now: Instant) {
        self.since.get_or_insert(now);
    }

    pub fn stops(&mut self, now: Instant) {
        self.so_far = self.shows(now);
        self.since = None;
    }

    pub fn shows(&self, now: Instant) -> Duration {
        let running = self.since.map(|since| now.saturating_duration_since(since));
        self.so_far + running.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_counts_only_while_it_goes_on() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut watch = Stopwatch::default();
        assert_eq!(watch.shows(at(5)), Duration::ZERO);
        watch.goes_on(at(5));
        watch.goes_on(at(8));
        assert_eq!(watch.shows(at(9)), Duration::from_secs(4));
        watch.stops(at(10));
        watch.stops(at(20));
        assert_eq!(watch.shows(at(30)), Duration::from_secs(5));
        watch.goes_on(at(30));
        assert_eq!(watch.shows(at(31)), Duration::from_secs(6));
    }
}
