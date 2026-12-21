use std::time::Duration;

#[derive(Default)]
pub struct Samples(Vec<f64>);

impl Samples {
    pub fn add(&mut self, value: f64) {
        self.0.push(value);
    }

    pub fn add_time(&mut self, time: Duration) {
        self.add(time.as_secs_f64() * 1000.);
    }

    pub fn summary(&self, unit: &str) -> String {
        format!(
            "median {:.2} {unit}, p99 {:.2} {unit}, max {:.2} {unit}, n {}",
            self.percentile(50.),
            self.percentile(99.),
            self.percentile(100.),
            self.0.len()
        )
    }

    pub fn median(&self) -> f64 {
        self.percentile(50.)
    }

    pub fn lowest(&self) -> f64 {
        self.percentile(0.)
    }

    #[cfg(feature = "headless")]
    pub fn count(&self) -> usize {
        self.0.len()
    }

    fn percentile(&self, percent: f64) -> f64 {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        let rank = (percent / 100. * sorted.len() as f64).ceil() as usize;
        sorted[rank.max(1) - 1]
    }
}
